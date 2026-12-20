use pe_network::{
    build_avtransport_set_uri_soap, build_ssdp_msearch, normalize_unc_path,
    parse_avtransport_control_url, parse_http_directory_index, parse_ssdp_response,
    parse_webdav_propfind,
};
use url::Url;

#[test]
fn parses_webdav_propfind_and_http_index_safely() {
    let base = Url::parse("https://nas.local/movies/").unwrap();
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/movies/</D:href>
    <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/movies/HDR%20Demo.mkv</D:href>
    <D:propstat><D:prop><D:displayname>HDR Demo.mkv</D:displayname><D:getcontentlength>4200000000</D:getcontentlength><D:getcontenttype>video/x-matroska</D:getcontenttype></D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>javascript:alert(1)</D:href>
    <D:propstat><D:prop><D:displayname>Bad</D:displayname></D:prop></D:propstat>
  </D:response>
</D:multistatus>"#;
    let items = parse_webdav_propfind(xml, &base).expect("propfind");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "HDR Demo.mkv");
    assert_eq!(items[0].size_bytes, Some(4_200_000_000));
    assert!(!items[0].is_dir);

    let html = r#"<a href="../">Parent</a><a href="Series/">Series/</a><a href="Film%204K.mp4">Film</a><a href="https://evil.other/a.mp4">Offsite</a>"#;
    let indexed = parse_http_directory_index(html, &base);
    assert_eq!(indexed.len(), 2);
    assert!(indexed[0].is_dir);
    assert_eq!(indexed[1].name, "Film 4K.mp4");
}

#[test]
fn validates_unc_paths_and_escapes_dlna_soap() {
    assert_eq!(
        normalize_unc_path(r"\\192.168.1.5\Media\Movie.mkv").as_deref(),
        Some(r"\\192.168.1.5\Media\Movie.mkv")
    );
    assert!(normalize_unc_path(r"\\server\share\..\secret").is_none());

    let msearch = build_ssdp_msearch("urn:schemas-upnp-org:device:MediaRenderer:1", 2);
    assert!(msearch.contains("239.255.255.250:1900"));

    let resp = "HTTP/1.1 200 OK\r\nLOCATION: http://192.168.1.20:8060/dial\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\nSERVER: SmartTV/1.0\r\nUSN: uuid:1234::urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n";
    let dev = parse_ssdp_response(resp).expect("ssdp device");
    assert!(dev.is_renderer);
    assert_eq!(dev.location, "http://192.168.1.20:8060/dial");

    let soap = build_avtransport_set_uri_soap(
        "http://192.168.1.10:8080/v.mkv?a=1&b=2",
        "Movie <HDR> & \"Fun\"",
    )
    .expect("soap");
    assert!(soap.contains("&amp;b=2"));
    assert!(soap.contains("&amp;lt;HDR&amp;gt;"));
    assert!(!soap.contains("<HDR>"));
    assert!(build_avtransport_set_uri_soap("file:///C:/a.mkv", "x").is_err());

    let desc_xml = r#"<root><device><serviceList><service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/rc</controlURL></service><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/upnp/control/AVTransport1</controlURL></service></serviceList></device></root>"#;
    let loc = Url::parse("http://192.168.1.20:8060/device.xml").unwrap();
    assert_eq!(
        parse_avtransport_control_url(desc_xml, &loc).as_deref(),
        Some("http://192.168.1.20:8060/upnp/control/AVTransport1")
    );
}
