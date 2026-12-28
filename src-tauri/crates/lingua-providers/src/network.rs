//! The way to a server: which addresses belong to this computer, which
//! connections go through a proxy, and why Windows refuses an encrypted one.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use reqwest::{Proxy, Url};
use std::error::Error;
use std::net::IpAddr;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

/// True for an address of this computer. What is sent there does not leave it.
pub fn is_loopback(url: &Url) -> bool {
    match host_ip(url) {
        Some(ip) => ip.is_loopback(),
        None => url.host_str().is_some_and(|h| h == "localhost" || h.ends_with(".localhost")),
    }
}

pub fn host_ip(url: &Url) -> Option<IpAddr> {
    url.host_str()?.trim_matches(['[', ']']).parse().ok()
}

/// The proxy that the environment or Windows names, for every client of LINGUA.
///
/// reqwest asks for every new connection, so a proxy that is switched on or off
/// while LINGUA runs counts from the next connection on.
pub fn system_proxy() -> Proxy {
    beyond_this_computer(|url| named_proxy(&Matcher::from_env(), &Matcher::from_system(), &windows_exceptions(), url))
}

/// Never sends an address of this computer to a proxy. The proxy would look for
/// the server on its own computer, and what the user keeps here would leave.
fn beyond_this_computer(rule: impl Fn(&Url) -> Option<Url> + Send + Sync + 'static) -> Proxy {
    Proxy::custom(move |url| if is_loopback(url) { None } else { rule(url) })
}

fn named_proxy(environment: &Matcher, windows: &Matcher, exceptions: &str, url: &Url) -> Option<Url> {
    let target = url.as_str().parse().ok()?;
    if let Some(proxy) = environment.intercept(&target) {
        return address(proxy.uri().scheme_str()?, &proxy);
    }
    // hyper-util knows all exceptions but this one, which means every name without a dot.
    let is_plain_name = host_ip(url).is_none() && url.host_str().is_some_and(|h| !h.contains('.'));
    if is_plain_name && exceptions.split(';').any(|e| e.trim() == "<local>") {
        return None;
    }
    // Windows writes "https=host:port" for the proxy of all https addresses. That
    // says nothing about the way to the proxy itself, which is not encrypted.
    address("http", &windows.intercept(&target)?)
}

/// What the user has excepted from the proxy in Windows, for example "192.168.*;<local>".
fn windows_exceptions() -> String {
    let mut text = [0u16; 4096];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: Windows writes at most `size` bytes into the text.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"),
            w!("ProxyOverride"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // A zero ends the text.
    let text = text.split(|c| *c == 0).next().filter(|_| read.is_ok());
    String::from_utf16_lossy(text.unwrap_or_default())
}

/// The address of a proxy with the name and the password for it. hyper-util
/// has them only as a finished header.
fn address(scheme: &str, proxy: &Intercept) -> Option<Url> {
    let mut url = Url::parse(&format!("{scheme}://{}", proxy.uri().authority()?)).ok()?;
    if let Some(login) = proxy.basic_auth().and_then(|h| h.to_str().ok()?.strip_prefix("Basic ")) {
        let login = String::from_utf8(BASE64_STANDARD.decode(login).ok()?).ok()?;
        let (name, password) = login.split_once(':')?;
        // In an address a percent sign begins an encoded character.
        url.set_username(&name.replace('%', "%25")).ok()?;
        url.set_password(Some(&password.replace('%', "%25"))).ok()?;
    }
    Some(url)
}

/// Why Windows refused the encrypted connection, for example a certificate that it does not trust.
pub fn tls_error(error: &reqwest::Error) -> Option<&native_tls::Error> {
    std::iter::successors(error.source(), |&e| e.source()).find_map(|e| e.downcast_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// A server, or a proxy, that answers everything.
    async fn listener() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(any()).respond_with(ResponseTemplate::new(200)).mount(&server).await;
        server
    }

    async fn asked_for(server: &MockServer) -> Vec<String> {
        server.received_requests().await.unwrap().iter().map(|r| r.url.to_string()).collect()
    }

    async fn get(client: &reqwest::Client, address: &str) {
        assert!(client.get(address).send().await.unwrap().status().is_success());
    }

    #[test]
    fn addresses_of_this_computer_are_told_apart() {
        for here in ["localhost:11434", "LOCALHOST", "ollama.localhost", "127.0.0.1:8000", "127.9.9.9", "[::1]:8000"] {
            assert!(is_loopback(&url(&format!("http://{here}/v1"))), "{here}");
        }
        for elsewhere in ["nas.local", "192.168.1.5:8000", "localhost.example.com", "mylocalhost", "[fe80::1]"] {
            assert!(!is_loopback(&url(&format!("http://{elsewhere}/v1"))), "{elsewhere}");
        }
    }

    #[tokio::test]
    async fn a_server_on_this_computer_is_reached_without_the_proxy() {
        let (server, proxy) = (listener().await, listener().await);
        let rule = beyond_this_computer({
            let proxy = url(&proxy.uri());
            move |_| Some(proxy.clone())
        });
        let client = reqwest::Client::builder().proxy(rule).build().unwrap();
        let here = format!("{}/v1/models", server.uri());
        get(&client, &here).await;
        get(&client, "http://nas.example/v1/models").await;
        assert_eq!(asked_for(&server).await, ["http://localhost/v1/models"]);
        assert_eq!(asked_for(&proxy).await, ["http://nas.example/v1/models"]);
    }

    #[tokio::test]
    async fn a_proxy_that_changes_counts_from_the_next_connection_on() {
        let (first, second) = (listener().await, listener().await);
        let setting = Arc::new(Mutex::new(url(&first.uri())));
        let rule = beyond_this_computer({
            let setting = setting.clone();
            move |_| Some(setting.lock().unwrap().clone())
        });
        let client = reqwest::Client::builder().proxy(rule).build().unwrap();
        get(&client, "http://one.example/").await;
        *setting.lock().unwrap() = url(&second.uri());
        get(&client, "http://two.example/").await;
        assert_eq!(asked_for(&first).await, ["http://one.example/"]);
        assert_eq!(asked_for(&second).await, ["http://two.example/"]);
    }

    #[tokio::test]
    async fn the_name_and_the_password_reach_the_proxy() {
        let proxy = listener().await;
        let environment = format!("http://anna:100%25%40home@{}", proxy.address());
        let rule = beyond_this_computer(move |url| {
            named_proxy(&Matcher::builder().all(&environment).build(), &Matcher::builder().build(), "", url)
        });
        let client = reqwest::Client::builder().proxy(rule).build().unwrap();
        get(&client, "http://nas.example/").await;
        let requests = proxy.received_requests().await.unwrap();
        let login = BASE64_STANDARD.encode("anna:100%@home");
        assert_eq!(requests[0].headers["proxy-authorization"], format!("Basic {login}").as_str());
    }

    #[test]
    fn a_proxy_of_windows_is_spoken_to_without_encryption() {
        let nothing = Matcher::builder().build();
        // This is what "https=proxy:8888" in the settings of Windows becomes.
        let per_protocol = || Matcher::builder().https("https://proxy:8888").build();
        let target = url("https://api.example.com/v1");
        assert_eq!(named_proxy(&nothing, &per_protocol(), "", &target), Some(url("http://proxy:8888")));
        assert_eq!(named_proxy(&nothing, &per_protocol(), "", &url("http://nas.example")), None);
        // Somebody who writes https:// into the environment means it.
        assert_eq!(named_proxy(&per_protocol(), &nothing, "", &target), Some(url("https://proxy:8888")));
    }

    #[test]
    fn names_without_a_dot_follow_the_exception_for_local_addresses() {
        let nothing = Matcher::builder().build();
        let windows = Matcher::builder().all("http://proxy:8888").build();
        for (address, exceptions, needs_proxy) in [
            ("http://nas:11434/v1", "192.168.*;<local>", false),
            ("http://nas:11434/v1", "192.168.*", true),
            ("http://nas.example/v1", "<local>", true),
            ("http://[fd00::1]:11434/v1", "<local>", true),
        ] {
            let proxy = named_proxy(&nothing, &windows, exceptions, &url(address));
            assert_eq!(proxy.is_some(), needs_proxy, "{address} with {exceptions}");
        }
    }
}
