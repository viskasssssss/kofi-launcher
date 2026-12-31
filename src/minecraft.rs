use serde::Deserialize;
use serde_json::json;
use std::io::Read;
use std::time::Duration;

const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MAX_SKIN_BYTES: u64 = 2 * 1024 * 1024;

pub struct MinecraftAccount {
    pub name: String,
    pub skin_png: Vec<u8>,
}

#[derive(Deserialize)]
struct XboxTokenResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<Xui>,
}

#[derive(Deserialize)]
struct Xui {
    uhs: String,
}

#[derive(Deserialize)]
struct MinecraftLoginResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct MinecraftProfile {
    name: String,
    #[serde(default)]
    skins: Vec<ProfileSkin>,
}

#[derive(Deserialize)]
struct ProfileSkin {
    #[serde(default)]
    state: String,
    url: String,
}

pub fn load_account(microsoft_access_token: &str) -> Result<MinecraftAccount, String> {
    let agent = agent();

    let (xbl_token, _xbl_uhs) = xbox_authenticate(&agent, microsoft_access_token)?;
    let (xsts_token, xsts_uhs) = xbox_authorize(&agent, &xbl_token)?;
    let minecraft_token = minecraft_login(&agent, &xsts_uhs, &xsts_token)?;
    let profile = minecraft_profile(&agent, &minecraft_token)?;

    let skin_url = profile
        .skins
        .iter()
        .find(|skin| skin.state == "ACTIVE")
        .or_else(|| profile.skins.first())
        .map(|skin| skin.url.clone())
        .ok_or("This Minecraft account has no skin.")?;
    let skin_png = download(&agent, &skin_url)?;

    Ok(MinecraftAccount {
        name: profile.name,
        skin_png,
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(30))
        .build()
}

fn xbox_authenticate(agent: &ureq::Agent, ms_access_token: &str) -> Result<(String, String), String> {
    let body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}"),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    let response = agent
        .post(XBL_URL)
        .set("Accept", "application/json")
        .set("x-xbl-contract-version", "1")
        .send_json(body)
        .map_err(|e| http_error(e, "Xbox Live sign-in failed"))?;
    read_xbox_token(response, "Xbox Live sign-in failed")
}

fn xbox_authorize(agent: &ureq::Agent, xbl_token: &str) -> Result<(String, String), String> {
    let body = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token],
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT",
    });
    let response = match agent
        .post(XSTS_URL)
        .set("Accept", "application/json")
        .set("x-xbl-contract-version", "1")
        .send_json(body)
    {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => {
            let text = response.into_string().unwrap_or_default();
            let code = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|value| value.get("XErr").and_then(|c| c.as_u64()));
            return Err(match code {
                Some(2148916233) => {
                    "This Microsoft account has no Xbox profile. Create one at xbox.com first.".into()
                }
                Some(2148916238) => {
                    "This is a child account. An adult must add it to a Microsoft family first.".into()
                }
                _ => format!("Xbox Live authorization failed: {text}"),
            });
        }
        Err(error) => return Err(http_error(error, "Xbox Live authorization failed")),
    };
    read_xbox_token(response, "Xbox Live authorization failed")
}

fn read_xbox_token(response: ureq::Response, context: &str) -> Result<(String, String), String> {
    let parsed: XboxTokenResponse = response
        .into_json()
        .map_err(|e| format!("{context}: cannot read the response ({e})."))?;
    let uhs = parsed
        .display_claims
        .xui
        .into_iter()
        .next()
        .map(|xui| xui.uhs)
        .ok_or_else(|| format!("{context}: the response has no user hash."))?;
    Ok((parsed.token, uhs))
}

fn minecraft_login(agent: &ureq::Agent, uhs: &str, xsts_token: &str) -> Result<String, String> {
    let body = json!({
        "identityToken": format!("XBL3.0 x={uhs};{xsts_token}"),
    });
    let response = agent
        .post(MC_LOGIN_URL)
        .set("Accept", "application/json")
        .send_json(body)
        .map_err(|e| http_error(e, "Minecraft login failed"))?;
    let parsed: MinecraftLoginResponse = response
        .into_json()
        .map_err(|e| format!("Minecraft login failed: cannot read the response ({e})."))?;
    Ok(parsed.access_token)
}

fn minecraft_profile(agent: &ureq::Agent, token: &str) -> Result<MinecraftProfile, String> {
    let response = agent
        .get(MC_PROFILE_URL)
        .set("Accept", "application/json")
        .set("Authorization", &format!("Bearer {token}"))
        .call();
    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) => {
            return Err("This Microsoft account has no Minecraft Java profile.".into());
        }
        Err(error) => return Err(http_error(error, "Cannot load the Minecraft profile")),
    };
    response
        .into_json()
        .map_err(|e| format!("Cannot read the Minecraft profile: {e}"))
}

fn download(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let response = agent
        .get(url)
        .set("User-Agent", "Kofi/0.1")
        .call()
        .map_err(|e| http_error(e, "Cannot download the skin"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_SKIN_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot download the skin: {e}"))?;
    Ok(bytes)
}

fn http_error(error: ureq::Error, context: &str) -> String {
    match error {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| {
                    value
                        .get("errorMessage")
                        .or_else(|| value.get("error_description"))
                        .or_else(|| value.get("error"))
                        .and_then(|field| field.as_str())
                        .map(str::to_string)
                })
                .unwrap_or(body);
            if detail.contains("Invalid app registration") {
                return format!(
                    "{context}: Minecraft has not approved this app yet. Submit the app client ID at https://aka.ms/mce-reviewappid and wait for approval."
                );
            }
            if detail.is_empty() {
                format!("{context} (HTTP {code}).")
            } else {
                format!("{context}: {detail}")
            }
        }
        ureq::Error::Transport(error) => format!("{context}: network error ({error})."),
    }
}
