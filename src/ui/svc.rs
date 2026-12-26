//! Dịch vụ làm gì: một câu dễ hiểu và một biểu tượng theo loại việc.
//!
//! Gần như mọi dịch vụ của Windows nằm trong một file DLL không có biểu tượng, nên danh sách toàn ô vuông giống nhau và tên
//! tiếng Anh. Câu chữ nằm ở khóa `does.` trong file ngôn ngữ, ở đây chỉ xếp loại.

use crate::lang::{maybe, tr};
use crate::model::Service;

/// Hình bánh răng, dùng khi chưa biết dịch vụ thuộc loại nào.
pub const GEAR: &str = "M9 6a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM9 2v2.5M9 13.5V16M2 9h2.5M13.5 9H16M4 4l1.8 1.8M12.2 12.2 14 14M14 4l-1.8 1.8M5.8 12.2 4 14";

/// Hình vẽ, rồi tới tên các dịch vụ thuộc loại đó.
const KINDS: [(&str, &str); 28] = [
    (
        "M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM2.5 9h13M9 2.5c-4 4-4 9 0 13M9 2.5c4 4 4 9 0 13",
        "bfe dhcp dnscache nlasvc netprofm nsi netman iphlpsvc ipxlatcfgsvc wcmsvc winhttpautoproxysvc \
         lanmanworkstation lanmanserver lmhosts fdphost fdrespub ssdpsrv upnphost lltdsvc ncbservice ncasvc \
         ncdautosetup dusmsvc sharedaccess alg qwave peerdistsvc webclient nettcpportsharing remoteaccess \
         rasman rasauto sstpsvc ikeext policyagent dot3svc eaphost snmptrap p2psvc pnrpsvc",
    ),
    ("M2.5 7a9.5 9.5 0 0 1 13 0M5 10a6 6 0 0 1 8 0M7.5 13a2.5 2.5 0 0 1 3 0", "wlansvc wwansvc icssvc rmsvc wfdsconmgrsvc wcncsvc wlpasvc"),
    (
        "M3 7h3l4-3.5v11L6 11H3zM12.5 6.5a3.5 3.5 0 0 1 0 5M14.5 4.5a6.5 6.5 0 0 1 0 9",
        "audiosrv audioendpointbuilder apxsvc midisrv npsmsvc wmpnetworksvc aarsvc",
    ),
    (
        "M5 7V3h8v4M5 13H3V7h12v6h-2M5 11h8v4.5H5z",
        "spooler printnotify printworkflowusersvc printdeviceconfigurationservice printscanbrokerservice \
         stisvc wiarpc fax",
    ),
    (
        "M9 2l6 2v5c0 3.5-2.5 5.8-6 7-3.5-1.2-6-3.5-6-7V4z",
        "windefend wdnissvc mdcoresvc sense securityhealthservice wscsvc mpssvc webthreatdefsvc \
         webthreatdefusersvc appidsvc wpcmonsvc wephostsvc",
    ),
    (
        "M5.5 6.5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8.5 9.5h7M13 9.5V12M15.5 9.5V12",
        "cryptsvc keyiso vaultsvc samss ngcsvc ngcctnrsvc wbiosrvc naturalauthentication bdesvc efs \
         certpropsvc scardsvr scdeviceenum scpolicysvc credentialenrollmentmanagerusersvc localkdc ssh-agent \
         semgrsvc walletservice",
    ),
    (
        "M9 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM3.5 15.5a5.5 5.5 0 0 1 11 0",
        "profsvc usermanager wlidsvc tokenbroker cloudidsvc seclogon netlogon gpsvc shpamsvc onesyncsvc \
         unistoresvc userdatasvc pimindexmaintenancesvc consentuxusersvc camsvc",
    ),
    (
        "M9 3v8M5.5 7.5 9 11l3.5-3.5M3 15h12",
        "wuauserv usosvc waasmedicsvc trustedinstaller bits dosvc wuappupsvc hpatchmon edgeupdate edgeupdatem \
         wisvc",
    ),
    (
        "M3 3h5v5H3zM10 3h5v5h-5zM3 10h5v5H3zM10 10h5v5h-5z",
        "appxsvc clipsvc licensemanager installservice pushtoinstall appreadiness staterepository msiserver \
         appinfo appmgmt appvclient entappsvc axinstsv pcasvc inventorysvc sppsvc clicktorunsvc \
         microsoftedgeelevationservice vsinstallerelevationservice filesynchelper wsaifabricsvc",
    ),
    (
        "M3 4h12v10H3zM3 10h12M12 12h1",
        "storsvc defragsvc vds smphost tieringengineservice refsdedupsvc svsvc msiscsi wpdbusenum \
         shellhwdetection trkwks cscservice workfolderssvc p9rdrservice",
    ),
    ("M3.5 9a5.5 5.5 0 1 1 1.7 4M3.5 15v-3.5H7M9 6v3l2 1.5", "vss swprv fhsvc sdrsvc wbengine cloudbackuprestoresvc"),
    ("M5.5 5.5l7 7L9 16V2l3.5 3.5-7 7", "bthserv btagservice bthavctpsvc bluetoothuserservice"),
    (
        "M5.5 5.5h7v7h-7zM7.5 2.5v3M10.5 2.5v3M7.5 12.5v3M10.5 12.5v3M2.5 7.5h3M2.5 10.5h3M12.5 7.5h3M12.5 10.5h3",
        "plugplay deviceinstall dsmsvc deviceassociationservice deviceassociationbrokersvc \
         devicepickerusersvc devicesflowusersvc devquerybroker sensorservice sensordataservice sensrsvc \
         jhi_service",
    ),
    (
        "M2.5 3.5h13v9h-13zM6.5 15.5h5M9 12.5v3",
        "dispbrokerdesktopsvc displayenhancementservice graphicsperfsvc warpjitsvc captureservice \
         coremessagingregistrar udkusersvc",
    ),
    ("M9 3 4.5 15M9 3l4.5 12M6.2 10.5h5.6", "themes fontcache fontcache3.0.0.0 lxpsvc"),
    (
        "M2 5h14v8H2zM4.5 7.5h1M7 7.5h1M10 7.5h1M12.5 7.5h1M5.5 10.5h7",
        "textinputmanagementservice tabletinputservice hidserv mskeyboardfilter penservice cbdhsvc \
         gameinputsvc gameinputredistservice",
    ),
    (
        "M5.5 5h7a3.5 3.5 0 0 1 3.5 3.5V13h-2.5L11.5 11h-5l-2 2H2V8.5A3.5 3.5 0 0 1 5.5 5zM6 7v2.5M4.7 8.2h2.6M11.5 8.2h1",
        "xblauthmanager xblgamesave xboxgipsvc xboxnetapisvc gamingservices gamingservicesnet \
         bcastdvruserservice",
    ),
    ("M2.5 5.5h3l1-2h5l1 2h3v9h-13zM9 7a2.7 2.7 0 1 0 0 5.4A2.7 2.7 0 0 0 9 7z", "frameserver frameservermonitor"),
    ("M2.5 3.5h13v9h-13zM6.5 15.5h5M6 8h5.5M9.5 6l2 2-2 2", "termservice sessionenv umrdpservice winrm remoteregistry sshd"),
    ("M5.5 2h7v14h-7zM8 13.5h2", "phonesvc tapisrv messagingservice smsrouter cdpsvc cdpusersvc"),
    ("M9 16c-3-3.5-5-6-5-8.5a5 5 0 0 1 10 0c0 2.5-2 5-5 8.5zM9 6a1.6 1.6 0 1 0 0 3.2A1.6 1.6 0 0 0 9 6z", "lfsvc mapsbroker"),
    ("M9 2.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM9 5.5V9l2.5 1.5", "w32time tzautoupdate autotimesvc schedule timebrokersvc"),
    ("M8 3a5 5 0 1 0 0 10A5 5 0 0 0 8 3zM11.5 11.5l4 4", "wsearch"),
    (
        "M4.5 12.5V8a4.5 4.5 0 0 1 9 0v4.5M3 12.5h12M7.5 15h3",
        "wpnservice wpnuserservice sens eventsystem systemeventsbroker brokerinfrastructure dmwappushservice",
    ),
    (
        "M2 9.5h3l2-5 3.5 9 2-4H16",
        "diagtrack wersvc wercplsupport dps wdiservicehost wdisystemhost diagsvc troubleshootingsvc eventlog \
         wecsvc pla perfhost wmiapsrv whesvc wuqisvc sysmain vsstandardcollectorservice150",
    ),
    (
        "M3.5 4.5c0-2.5 11-2.5 11 0c0 2.5-11 2.5-11 0zM3.5 4.5v9c0 2.5 11 2.5 11 0v-9M3.5 9c0 2.5 11 2.5 11 0",
        "mssqlserver sqlserveragent sqlbrowser sqltelemetry sqlwriter msdtc ktmrm dssvc",
    ),
    (
        "M9 2l6 3.5v7L9 16l-6-3.5v-7zM3 5.5 9 9l6-3.5M9 9v7",
        "hvhost hns nvagent vmcompute vmms wslservice vmicguestinterface vmicheartbeat vmickvpexchange \
         vmicrdv vmicshutdown vmictimesync vmicvmsession vmicvss",
    ),
    ("M9 2v7M5 4.5a6 6 0 1 0 8 0", "power"),
];

/// Tên gốc viết thường. Dịch vụ theo người dùng có thêm đuôi _ và mã phiên.
pub fn base(name: &str) -> String {
    let low = name.to_lowercase();
    match low.rsplit_once('_') {
        Some((a, b)) if !b.is_empty() && b.bytes().all(|c| c.is_ascii_hexdigit()) => a.into(),
        _ => low,
    }
}

/// Dịch vụ này đúng là của Microsoft. Tên dịch vụ thì ai cũng đặt được, nên chỉ khi đó mới dùng câu và hình có sẵn.
fn genuine(s: &Service) -> bool {
    s.file.as_ref().is_some_and(|f| f.valid() && f.sig.microsoft)
}

/// Hình theo loại việc. None nghĩa là nên dùng biểu tượng của chính chương trình.
pub fn picture(s: &Service) -> Option<&'static str> {
    if !genuine(s) {
        return None;
    }
    let name = base(&s.name);
    let known = KINDS.iter().find(|k| k.1.split(' ').any(|n| n == name)).map(|k| k.0);
    known.or((s.system || maybe(&format!("does.{name}")).is_some()).then_some(GEAR))
}

/// Một câu cho biết dịch vụ làm gì.
pub fn does(s: &Service) -> String {
    let Some(f) = &s.file else { return s.name.to_string() };
    if genuine(s)
        && let Some(t) = maybe(&format!("does.{}", base(&s.name)))
    {
        return t.into();
    }
    let said = first_sentence(&s.about);
    match (said.is_empty(), f.valid()) {
        (false, true) => said.into(),
        (false, false) => tf!("svcClaims", said),
        // Driver qua kiểm định do Microsoft ký hộ, nên tên người ký không cho biết hãng nào.
        (true, true) if f.sig.hardware && !f.company.is_empty() => tf!("svcBy", f.company),
        (true, true) if !f.sig.signer.is_empty() => tf!("svcBy", f.sig.signer),
        _ => tr("svcNoAbout").into(),
    }
}

/// Mô tả của Windows có khi dài cả nghìn chữ, còn mỗi dòng chỉ đủ chỗ cho câu đầu.
fn first_sentence(s: &str) -> &str {
    let s = s.trim();
    let line = s.lines().next().unwrap_or("");
    let end = line.find(". ").unwrap_or(line.len()).min(line.char_indices().nth(200).map_or(line.len(), |c| c.0));
    line[..end].trim_end_matches('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FileInfo, SigState, Signature};
    use std::sync::Arc;

    fn service(name: &str, about: &str, state: SigState, microsoft: bool) -> Service {
        let sig = Signature { state, microsoft, signer: "Hãng A".into(), ..Default::default() };
        Service {
            name: name.into(),
            about: about.into(),
            system: microsoft,
            file: Some(Arc::new(FileInfo { sig, ..Default::default() })),
            ..Default::default()
        }
    }

    #[test]
    fn every_kind_has_a_sentence() {
        let mut seen = std::collections::HashSet::new();
        for n in KINDS.iter().flat_map(|k| k.1.split(' ')) {
            assert!(maybe(&format!("does.{n}")).is_some(), "chưa có câu cho {n:?}");
            assert!(seen.insert(n), "{n} nằm ở hai loại");
        }
    }

    #[test]
    fn only_genuine_services_get_our_words() {
        let real = service("Spooler", "This service spools print jobs. More.", SigState::Valid, true);
        assert!(does(&real) == tr("does.spooler") && picture(&real).is_some_and(|p| p != GEAR));
        // Mã độc đặt tên trùng dịch vụ của Windows thì không được mượn lời giới thiệu.
        for state in [SigState::Valid, SigState::None] {
            let fake = service("Spooler", "", state, false);
            assert!(does(&fake) != tr("does.spooler") && picture(&fake).is_none());
        }
        let claims = does(&service("x", "Keeps Windows safe. Do not stop.", SigState::None, false));
        assert_eq!(claims, tf!("svcClaims", "Keeps Windows safe"));
        assert_eq!(does(&service("x", "", SigState::Valid, false)), tf!("svcBy", "Hãng A"));
        assert_eq!(does(&Service { name: "Spooler".into(), ..Default::default() }), "Spooler", "chưa kiểm tra xong");
    }

    #[test]
    fn names_and_sentences() {
        assert_eq!((base("cbdhsvc_4F3a1"), base("jhi_service")), ("cbdhsvc".into(), "jhi_service".into()));
        assert_eq!(first_sentence("  One 3.0 thing. Two.\nThree"), "One 3.0 thing");
        assert_eq!(first_sentence("Dòng một.\r\nDòng hai"), "Dòng một");
        assert_eq!(first_sentence(&"ă".repeat(900)).chars().count(), 200);
    }
}
