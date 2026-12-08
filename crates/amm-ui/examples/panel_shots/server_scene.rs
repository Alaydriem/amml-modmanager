use std::path::Path;

use amm_core::config::ManagerConfig;
use amm_core::services::manager::ManagerService;
use amm_core::structs::registry::ModIndex;

// A servers mod alone in its manager, once with its list (three records) and once reading a list from a URL: the
// General tab shots of the list controls
pub struct ServerScene {
    pub manager: ManagerService,
    pub url_manager: ManagerService,
    pub servers: ModIndex,
}

impl ServerScene {
    const DESCRIPTOR: &str = include_str!("../../fixtures/servers_settings.hcl");
    const SURVIVAL: &str = "survival.png";
    const TRULY: &str = "truly.png";
    const DESCRIPTION: &str = "A long-running community survival world. Weekly build nights, a shared market and a nether hub that everyone helped dig.";

    pub fn new() -> Result<Self, String> {
        let dir = std::env::temp_dir().join("amm-ui-panel-shots").join("servers");
        Self::write_image(&dir, Self::SURVIVAL, [60, 110, 70])?;
        Self::write_image(&dir, Self::TRULY, [120, 90, 200])?;
        let (manager, servers) = Self::manager(&dir)?;
        let (mut url_manager, _) = Self::manager(&dir)?;
        let fail = |error: amm_core::errors::ManagerError| error.to_string();
        url_manager.edit_draft(servers, "source.mode", hcl::Value::from("url"), 0).map_err(fail)?;
        let address = hcl::Value::from("https://servers.trulybedrock.com");
        url_manager.edit_draft(servers, "source.url", address, 0).map_err(fail)?;
        Ok(Self { manager, url_manager, servers })
    }

    // a manager that holds the mod and its three records
    fn manager(dir: &Path) -> Result<(ManagerService, ModIndex), String> {
        let mut manager = ManagerService::new(ManagerConfig::default(), None);
        let (servers, _) =
            manager.register(Self::DESCRIPTOR, None, dir).map_err(|error| format!("servers: {error}"))?;
        let records = hcl::Value::Array(vec![
            Self::record(("Alaydriem SMP", "smp.alaydriem.com", 19132), ("", ""), (Self::SURVIVAL, "", Self::SURVIVAL)),
            Self::record(
                ("Truly Bedrock", "play.trulybedrock.com", 19132),
                ("Survival, no resets since 2019", Self::DESCRIPTION),
                (Self::TRULY, "", Self::TRULY),
            ),
            Self::record(("Build Night Test", "192.168.1.40", 19133), ("", ""), ("", "", "")),
        ]);
        manager.edit_draft(servers, "servers", records, 0).map_err(|error| error.to_string())?;
        manager.set_panel_open(true);
        Ok((manager, servers))
    }

    fn record(
        (name, host, port): (&str, &str, i64),
        (tagline, description): (&str, &str),
        (background, logo, card): (&str, &str, &str),
    ) -> hcl::Value {
        let mut map = hcl::Map::new();
        map.insert("name".to_owned(), hcl::Value::from(name));
        map.insert("host".to_owned(), hcl::Value::from(host));
        map.insert("port".to_owned(), hcl::Value::from(port));
        map.insert("tagline".to_owned(), hcl::Value::from(tagline));
        map.insert("description".to_owned(), hcl::Value::from(description));
        map.insert("background".to_owned(), hcl::Value::from(background));
        map.insert("logo".to_owned(), hcl::Value::from(logo));
        map.insert("card".to_owned(), hcl::Value::from(card));
        hcl::Value::Object(map)
    }

    // a 320 by 180 gradient in the given tint, in the mod's images folder
    fn write_image(dir: &Path, name: &str, tint: [u8; 3]) -> Result<(), String> {
        let folder = dir.join("images");
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let picture = image::RgbaImage::from_fn(320, 180, |x, y| {
            let along = (f64::from(x) + f64::from(y)) / 500.0;
            let shade = |channel: u8| (f64::from(channel) * (0.45 + 0.9 * along)).min(255.0) as u8;
            image::Rgba([shade(tint[0]), shade(tint[1]), shade(tint[2]), 255])
        });
        picture.save(folder.join(name)).map_err(|error| error.to_string())
    }
}
