//! OWASP A5: encoded app intents are refused before any launch reaches the fake phone.
use agentroid_core::fake::{FakeClock, FakeDevice};
use agentroid_core::gate::Call;
use agentroid_core::screenguard::{decide_launch, uri_findings, Kind, Verdict};
use agentroid_core::transport::Core;

#[test]
fn android_app_uris_are_refused_on_every_launch_path() {
    for uri in [
        "android-app://com.example.app",
        "android-app://com.example.app/https/example.com/path",
        "android-app://com.example.app/#Intent;action=android.intent.action.SEND;end",
        "android-app://com.example.app/#Intent;component=com.android.settings/.Settings;end",
        " ANDROID-APP://com.example.app ",
        "android-app:",
    ] {
        assert!(
            uri_findings(uri).iter().any(|f| f.kind == Kind::Security),
            "{uri}"
        );
        let calls = [
            Call::OpenUrl {
                uri: uri.into(),
                package: None,
            },
            Call::OpenUrl {
                uri: uri.into(),
                package: Some("com.example.browser".into()),
            },
            Call::StartActivity {
                component: "com.example.app/.MainActivity".into(),
                action: Some("android.intent.action.VIEW".into()),
                data: Some(uri.into()),
            },
        ];
        for call in calls {
            let decision = decide_launch(&call).unwrap();
            assert_eq!(decision.verdict, Verdict::Blocked, "{call:?}");
            assert_eq!(decision.kind, Some(Kind::Security));
            let mut core = Core::new(FakeDevice::new(), FakeClock::new());
            let result = core.call(None, &call);
            // The malformed forms may be rejected by validation before the screen guard.
            assert!(result.is_err(), "{result:?}");
            assert!(
                core.transport.acted.is_empty(),
                "{call:?} reached the phone"
            );
        }
    }
    // Ordinary web links and a scheme name appearing only in a path stay allowed.
    for uri in [
        "http://example.com",
        "https://example.com/path",
        "https://example.com/android-app://com.example.app",
        "android-application://com.example.app",
    ] {
        let call = Call::OpenUrl {
            uri: uri.into(),
            package: None,
        };
        assert_eq!(
            decide_launch(&call).unwrap().verdict,
            Verdict::Allowed,
            "{uri}"
        );
    }
    let call = Call::OpenUrl {
        uri: "intent://example.com/#Intent;scheme=https;end".into(),
        package: None,
    };
    assert_eq!(decide_launch(&call).unwrap().verdict, Verdict::Blocked);
}
