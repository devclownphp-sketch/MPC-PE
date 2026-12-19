#![forbid(unsafe_code)]

pub mod dlna;
pub mod protocols;
pub mod webdav;

pub use dlna::{
    DlnaDevice, build_avtransport_play_soap, build_avtransport_set_uri_soap,
    build_avtransport_stop_soap, build_ssdp_msearch, discover_dlna_devices,
    parse_avtransport_control_url, parse_ssdp_response, xml_escape,
};
pub use protocols::{
    NetworkScheme, ParsedNetworkUrl, RouteBackend, SrtStreamParams, classify_network_url,
    parse_ftp_list_line, parse_srt_params, smb_url_to_unc,
};
pub use webdav::{
    NetworkEntry, normalize_unc_path, parse_http_directory_index, parse_webdav_propfind,
};
