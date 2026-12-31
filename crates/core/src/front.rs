//! What is in front on the phone, read back after an acting call, so that a reply says what was seen
//! and not only what was sent. One shell line; the parsing is pure.

/// One `dumpsys window`, cut on the phone to the focused window, the lock screen and the screen state.
pub const FRONT_LINE: &str = "dumpsys window | grep -o -E 'mCurrentFocus=.*|isKeyguardShowing=(true|false)|mShowingLockscreen=(true|false)|mAwake=(true|false)'";

/// One read of the front window. Every field is only what the phone printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Front {
    /// The focused window's package, when the window belongs to an activity.
    pub package: Option<String>,
    /// Its activity class, in full.
    pub activity: Option<String>,
    /// The title of a focused window that is not an activity (the shade, a crash box, a pop-up).
    pub title: Option<String>,
    pub locked: Option<bool>,
    pub awake: Option<bool>,
}

/// `.Main` in `com.x` is `com.x.Main`.
fn full_class(pkg: &str, class: &str) -> String {
    if class.starts_with('.') {
        format!("{pkg}{class}")
    } else {
        class.to_string()
    }
}

/// `package/class` to its two halves, the class in full.
pub fn split_component(c: &str) -> Option<(String, String)> {
    let (p, a) = c.trim().split_once('/')?;
    (!p.is_empty() && !a.is_empty() && !c.contains(char::is_whitespace))
        .then(|| (p.to_string(), full_class(p, a)))
}

impl Front {
    /// Parse [`FRONT_LINE`]'s output. `None` when it holds nothing about the screen at all.
    pub fn parse(out: &str) -> Option<Front> {
        let mut f = Front::default();
        let mut any = false;
        for l in out.lines().map(str::trim) {
            let flag = |k: &str| l.strip_prefix(k).and_then(|v| v.parse::<bool>().ok());
            if let Some(w) = l.strip_prefix("mCurrentFocus=") {
                any = true;
                // one line per display: the first that has a focused window
                if f.package.is_none() && f.title.is_none() {
                    f.window(w);
                }
            } else if let Some(v) =
                flag("isKeyguardShowing=").or_else(|| flag("mShowingLockscreen="))
            {
                any = true;
                f.locked = Some(f.locked.unwrap_or(false) || v);
            } else if let Some(v) = flag("mAwake=") {
                any = true;
                f.awake.get_or_insert(v);
            }
        }
        any.then_some(f)
    }

    /// `Window{1a2b u0 com.x/com.x.Main}`; `null` and a window on its way out leave the fields empty.
    fn window(&mut self, w: &str) {
        let Some(inner) = w
            .trim()
            .strip_prefix("Window{")
            .and_then(|r| r.strip_suffix('}'))
        else {
            return;
        };
        if inner.ends_with(" EXITING") {
            return;
        }
        let title = inner.splitn(3, ' ').nth(2).unwrap_or("").trim();
        if let Some((p, a)) = split_component(title) {
            self.package = Some(p);
            self.activity = Some(a);
        } else if !title.is_empty() {
            self.title = Some(title.chars().take(80).collect());
        }
    }

    /// Is this Android's own permission (or install) box?
    pub fn permission_box(&self) -> bool {
        self.package
            .as_deref()
            .is_some_and(|p| p.ends_with("permissioncontroller") || p.ends_with("packageinstaller"))
    }

    /// The front in a few words; `None` when no focused window was read.
    pub fn describe(&self) -> Option<String> {
        if self.awake == Some(false) {
            return Some("the screen is off".into());
        }
        let app = self.package.as_deref().map(|p| {
            if self.permission_box() {
                format!("a permission box ({p}) is in front")
            } else if self.activity.as_deref().is_some_and(|a| {
                a.ends_with(".ResolverActivity") || a.ends_with(".ChooserActivity")
            }) {
                format!("the app chooser ({p}) is in front")
            } else {
                format!("{p} is in front")
            }
        });
        if self.locked == Some(true) {
            // an app can show over the lock screen: name it, and still say locked
            return Some(app.map_or("the lock screen is in front".into(), |a| {
                format!("{a}, phone locked")
            }));
        }
        app.or_else(|| self.title.as_ref().map(|t| format!("{t:?} is in front")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_activity_the_lock_and_the_screen() {
        let f = Front::parse(
            "mCurrentFocus=Window{7d6 u0 com.x/.Main}\nmAwake=true\nisKeyguardShowing=false\n",
        )
        .unwrap();
        assert_eq!(f.package.as_deref(), Some("com.x"));
        assert_eq!(f.activity.as_deref(), Some("com.x.Main"));
        assert_eq!((f.locked, f.awake), (Some(false), Some(true)));
        assert_eq!(f.describe().unwrap(), "com.x is in front");
    }

    #[test]
    fn a_null_or_leaving_window_is_not_an_app() {
        for w in ["null", "Window{7d6 u0 com.x/.Main EXITING}"] {
            let f = Front::parse(&format!("mCurrentFocus={w}\nmAwake=true")).unwrap();
            assert_eq!((f.package.clone(), f.describe()), (None, None));
        }
        // a second display's window fills in for a null first one
        let f = Front::parse("mCurrentFocus=null\nmCurrentFocus=Window{1 u0 com.y/.B}").unwrap();
        assert_eq!(f.package.as_deref(), Some("com.y"));
        assert_eq!(Front::parse(""), None);
        assert_eq!(Front::parse("Can't find service: window"), None);
    }

    #[test]
    fn names_what_is_not_an_app() {
        let d = |s: &str| Front::parse(s).unwrap().describe().unwrap();
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 NotificationShade}\nisKeyguardShowing=true"),
            "the lock screen is in front"
        );
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 NotificationShade}\nisKeyguardShowing=false"),
            "\"NotificationShade\" is in front"
        );
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 com.cam/.Main}\nisKeyguardShowing=true"),
            "com.cam is in front, phone locked"
        );
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 com.x/.Main}\nmAwake=false"),
            "the screen is off"
        );
        assert_eq!(d("mCurrentFocus=Window{1 u0 com.google.android.permissioncontroller/com.android.permissioncontroller.permission.ui.GrantPermissionsActivity}"), "a permission box (com.google.android.permissioncontroller) is in front");
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 android/com.android.internal.app.ResolverActivity}"),
            "the app chooser (android) is in front"
        );
        assert_eq!(
            d("mCurrentFocus=Window{1 u0 Application Error: com.x}"),
            "\"Application Error: com.x\" is in front"
        );
    }
}
