//! Host check for the ladybird system description.
//!
//! `web_content` maps the control page, the bitmap, and the request regions.
//! It maps no network queue. `request_server` maps the network client queues.

#[cfg(test)]
mod tests {
    use std::{
        mem::size_of,
        path::{Path, PathBuf},
    };

    use lerux_ladybird_gfx::{
        BITMAP_VADDR, BROWSER_UI_GPU_CHANNEL, BROWSER_UI_PAINT_CHANNEL, CONTROL_VADDR, FRAME_BYTES,
        WEB_CONTENT_PAINT_CHANNEL,
    };
    use lerux_ladybird_http::{
        BODY_CAP, BODY_REGION, BODY_VADDR, REQUEST_NET_RX_CHANNEL, REQUEST_NET_TX_CHANNEL,
        REQUEST_REGION, REQUEST_SERVER_CHANNEL, REQUEST_VADDR, WEB_CONTENT_REQUEST_CHANNEL,
    };
    use lerux_ladybird_image::{
        ENCODED_REGION, ENCODED_VADDR, IMAGE_DECODER_CHANNEL, IMAGE_REGION, IMAGE_VADDR,
        PIXEL_REGION, PIXEL_VADDR, WEB_CONTENT_IMAGE_CHANNEL,
    };
    use lerux_sddf::{gpu_image, net_image, serial_image};

    use crate::{serial_sddf::hex_group, system::render_system};

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn rendered_ladybird_system_has_no_network_queue() {
        let root = repo_root();
        assert_manifests(&root);
        let xml = render_system(&root, "qemu_virt_aarch64_ladybird").expect("render ladybird");
        assert_programs(&xml);
        assert_irqs(&xml);
        assert_budgets(&xml);
        assert_channels(&xml);
        assert_graphics_regions(&xml);
        assert_image_regions(&xml);
        assert_web_content_maps_only_the_shared_pages(&xml);
        assert_web_worker_maps_the_request_page(&xml);
        assert_browser_ui_maps_the_client_regions(&xml);
        assert_request_server_maps_the_client_queues(&xml);
        assert_request_binding();
    }

    fn assert_manifests(root: &Path) {
        assert_web_manifest(root);
        assert_image_manifest(root);
        assert_request_manifest(root);
    }

    fn assert_web_manifest(root: &Path) {
        let web = std::fs::read_to_string(root.join("lerux-ladybird/pds/web-content/Cargo.toml"))
            .expect("web content manifest");
        let ui = std::fs::read_to_string(root.join("lerux-ladybird/pds/browser-ui/Cargo.toml"))
            .expect("browser ui manifest");
        let web_src =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/web-content/src/main.rs"))
                .expect("web content source");
        assert!(!web.contains("lerux-logging"), "web content manifest");
        assert!(
            !web.contains("lerux-interface-types"),
            "web content manifest"
        );
        assert!(!web.contains("lerux-sddf"), "web content manifest");
        assert!(!web.contains("lerux-tls"), "web content manifest");
        assert!(!web.contains("smoltcp"), "web content manifest");
        assert!(!ui.contains("lerux-ladybird-web"), "browser ui manifest");
        assert!(!ui.contains("lerux-ladybird-html"), "browser ui manifest");
        assert!(!ui.contains("lerux-logging"), "browser ui manifest");
        assert!(!ui.contains("lerux-interface-types"), "browser ui manifest");
        assert!(
            web_src.contains("heap_size = 2 * 1024 * 1024"),
            "web content heap"
        );
        assert!(
            web_src.contains("STACK_SIZE: usize = 0x1_0000"),
            "worker stack"
        );
        assert!(
            web_src.contains("https://host:8443/fixture.html"),
            "web content loads the smoke url"
        );
        assert!(
            web_src.contains("https://host:8443/frames.html"),
            "web content loads the frames url"
        );
        assert_web_content_has_no_baked_fixture(root);
    }

    fn assert_image_manifest(root: &Path) {
        let web_src =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/web-content/src/main.rs"))
                .expect("web content source");
        let decoder =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/image-decoder/src/main.rs"))
                .expect("image decoder source");
        assert!(
            web_src.contains("https://host:8443/image.html"),
            "web content loads the image url"
        );
        assert!(
            web_src.contains("https://host:8443/script.html"),
            "web content loads the script url"
        );
        assert!(
            !web_src.contains("decode_png"),
            "web content decodes the picture"
        );
        assert!(decoder.contains("decode_png"), "image decoder");
        assert!(
            decoder.contains("heap_size = 1024 * 1024"),
            "image decoder heap"
        );
        assert!(
            decoder.contains("STACK_SIZE: usize = 0x4000"),
            "image decoder worker stack"
        );
    }

    fn assert_request_manifest(root: &Path) {
        let request =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/request-server/Cargo.toml"))
                .expect("request server manifest");
        let request_src =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/request-server/src/net.rs"))
                .expect("request server net");
        let request_main =
            std::fs::read_to_string(root.join("lerux-ladybird/pds/request-server/src/main.rs"))
                .expect("request server source");
        assert!(request.contains("lerux-tls"), "request server manifest");
        assert!(request.contains("smoltcp"), "request server manifest");
        assert!(
            !request.contains("lerux-logging"),
            "request server manifest"
        );
        assert!(
            !request.contains("lerux-interface-types"),
            "request server manifest"
        );
        assert_eq!(
            request_src.matches("net_buffers_init(").count(),
            1,
            "transmit free queue is initialised once"
        );
        assert!(
            request_src.contains("net_buffers_init(&tx, 0)"),
            "transmit free queue base 0"
        );
        assert!(
            request_main.contains("heap_size = 1024 * 1024"),
            "request server heap"
        );
        assert!(
            request_main.contains("STACK_SIZE: usize = 0x8000"),
            "request server worker stack"
        );
    }

    fn assert_web_content_has_no_baked_fixture(root: &Path) {
        let dir = root.join("lerux-ladybird/pds/web-content");
        for path in rust_and_toml(&dir) {
            let text = std::fs::read_to_string(&path).expect("web content file");
            assert!(
                !text.contains("support/payload/fixtures/browser/html/fixture.html"),
                "web content still embeds the fixture"
            );
            assert!(
                !text.contains("lerux-http-fixture"),
                "web content still embeds the fixture"
            );
        }
    }

    fn rust_and_toml(dir: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let entries = std::fs::read_dir(dir).expect("web content directory");
        for entry in entries {
            let path = entry.expect("web content entry").path();
            if path.is_dir() {
                files.extend(rust_and_toml(&path));
                continue;
            }
            let Some(kind) = path.extension().and_then(|ext| ext.to_str()) else {
                continue;
            };
            if kind == "rs" || kind == "toml" {
                files.push(path);
            }
        }
        files
    }

    fn assert_programs(xml: &str) {
        for image in [
            "sddf-browser-ui.elf",
            "sddf-web-content.elf",
            "sddf-gpu-driver.elf",
            "sddf-gpu-virt.elf",
            "sddf-serial-driver.elf",
            "sddf-serial-virt-tx.elf",
            "sddf-serial-virt-rx.elf",
            "sddf-net-driver.elf",
            "sddf-net-virt-tx.elf",
            "sddf-net-virt-rx.elf",
            "sddf-net-copy.elf",
            "sddf-request-server.elf",
            "sddf-image-decoder.elf",
            "sddf-web-worker.elf",
        ] {
            assert!(xml.contains(&format!("path=\"{image}\"")), "{image}");
        }
        for absent in ["sddf-blk-driver.elf", "sddf-fatfs.elf", "sddf-shell.elf"] {
            assert!(!xml.contains(absent), "{absent}");
        }
        assert_eq!(xml.matches("<protection_domain ").count(), 14);
        assert_eq!(xml.matches("<channel>").count(), 17);
        assert!(!xml.contains("pp="));
        assert!(!xml.contains("name=\"blk_"));
    }

    fn assert_irqs(xml: &str) {
        assert!(xml.contains(&format!(
            "<irq irq=\"77\" id=\"{}\" />",
            gpu_image::DRIVER_IRQ_CHANNEL
        )));
        assert!(xml.contains(&format!(
            "<irq irq=\"33\" id=\"{}\" />",
            serial_image::DRIVER_IRQ_CHANNEL
        )));
        assert!(xml.contains(&format!(
            "<irq irq=\"79\" id=\"{}\" />",
            net_image::DRIVER_IRQ_CHANNEL
        )));
        assert!(!xml.contains("irq=\"78\""));
        assert!(xml.contains("phys_addr=\"0xa003000\""));
    }

    fn assert_budgets(xml: &str) {
        for (name, priority, budget) in [
            ("gpu_driver", 4, 4000),
            ("serial_driver", 4, 4000),
            ("serial_virt_tx", 3, 3000),
            ("serial_virt_rx", 3, 3000),
            ("gpu_virt", 3, 3000),
            ("net_driver", 4, 4000),
            ("net_virt_tx", 3, 3000),
            ("net_virt_rx", 3, 3000),
            ("net_copy", 2, 2000),
            ("web_content", 2, 2000),
            ("request_server", 2, 2000),
            ("image_decoder", 2, 2000),
            ("web_worker", 2, 2000),
            ("browser_ui", 1, 1000),
        ] {
            let line = format!(
                "<protection_domain name=\"{name}\" priority=\"{priority}\" budget=\"{budget}\" period=\"{budget}\" stack_size=\"0x10_000\">"
            );
            assert!(xml.contains(&line), "{name}");
        }
    }

    fn assert_channels(xml: &str) {
        assert_serial_and_gpu_channels(xml);
        assert_net_and_request_channels(xml);
    }

    fn assert_serial_and_gpu_channels(xml: &str) {
        assert_channel_ends(
            xml,
            &[
                ("serial_driver", serial_image::DRIVER_TX_CHANNEL),
                ("serial_virt_tx", serial_image::VIRT_TX_DRIVER_CHANNEL),
                ("serial_driver", serial_image::DRIVER_RX_CHANNEL),
                ("serial_virt_rx", serial_image::VIRT_RX_DRIVER_CHANNEL),
                ("serial_virt_tx", serial_image::VIRT_TX_CLIENT_CHANNEL),
                ("browser_ui", serial_image::CLIENT_TX_CHANNEL),
                ("serial_virt_rx", serial_image::VIRT_RX_CLIENT_CHANNEL),
                ("browser_ui", serial_image::CLIENT_RX_CHANNEL),
                ("gpu_driver", gpu_image::DRIVER_VIRT_CHANNEL),
                ("gpu_virt", gpu_image::VIRT_DRIVER_CHANNEL),
                ("gpu_virt", gpu_image::VIRT_CLIENT_CHANNEL),
                ("browser_ui", BROWSER_UI_GPU_CHANNEL),
                ("web_content", WEB_CONTENT_PAINT_CHANNEL),
                ("browser_ui", BROWSER_UI_PAINT_CHANNEL),
            ],
        );
    }

    fn assert_net_and_request_channels(xml: &str) {
        assert_channel_ends(
            xml,
            &[
                ("net_driver", net_image::DRIVER_RX_CHANNEL),
                ("net_virt_rx", net_image::VIRT_RX_DRIVER_CHANNEL),
                ("net_driver", net_image::DRIVER_TX_CHANNEL),
                ("net_virt_tx", net_image::VIRT_TX_DRIVER_CHANNEL),
                ("net_virt_rx", net_image::VIRT_RX_COPY_CHANNEL),
                ("net_copy", net_image::COPY_VIRT_CHANNEL),
                ("web_content", WEB_CONTENT_REQUEST_CHANNEL),
                ("request_server", REQUEST_SERVER_CHANNEL),
                ("net_copy", net_image::COPY_CLIENT_CHANNEL),
                ("request_server", REQUEST_NET_RX_CHANNEL),
                ("net_virt_tx", net_image::VIRT_TX_CLIENT_CHANNEL),
                ("request_server", REQUEST_NET_TX_CHANNEL),
                ("web_content", WEB_CONTENT_IMAGE_CHANNEL),
                ("image_decoder", IMAGE_DECODER_CHANNEL),
                ("web_content", lerux_ladybird_gfx::WEB_CONTENT_KEY_CHANNEL),
                ("browser_ui", lerux_ladybird_gfx::BROWSER_UI_KEY_CHANNEL),
                (
                    "web_content",
                    lerux_ladybird_gfx::WEB_CONTENT_WORKER_CHANNEL,
                ),
                ("web_worker", lerux_ladybird_gfx::WEB_WORKER_CHANNEL),
                ("web_worker", lerux_ladybird_http::WEB_WORKER_FETCH_CHANNEL),
                (
                    "request_server",
                    lerux_ladybird_http::REQUEST_SERVER_WORKER_CHANNEL,
                ),
            ],
        );
    }

    fn assert_channel_ends(xml: &str, ends: &[(&str, u8)]) {
        for (pd, id) in ends {
            assert!(
                xml.contains(&format!("<end pd=\"{pd}\" id=\"{id}\" />")),
                "{pd} {id}"
            );
        }
    }

    fn assert_client_data_size(xml: &str) {
        assert!(xml.contains(&format!(
            "name=\"gpu_client_data\" size=\"{}\"",
            hex_group(gpu_image::GPU_CLIENT_DATA_SIZE_LADYBIRD)
        )));
    }

    fn assert_graphics_regions(xml: &str) {
        assert_client_data_size(xml);
        for (region, addr) in [
            ("gpu_driver_events", gpu_image::GPU_DRIVER_EVENTS_VADDR),
            ("gpu_driver_req", gpu_image::GPU_DRIVER_REQ_VADDR),
            ("gpu_driver_resp", gpu_image::GPU_DRIVER_RESP_VADDR),
            ("gpu_driver_data", gpu_image::GPU_DRIVER_DATA_VADDR),
            ("gpu_client_events", gpu_image::GPU_CLIENT_EVENTS_VADDR),
            ("gpu_client_req", gpu_image::GPU_CLIENT_REQ_VADDR),
            ("gpu_client_resp", gpu_image::GPU_CLIENT_RESP_VADDR),
            ("gpu_client_data", gpu_image::GPU_CLIENT_DATA_VADDR),
        ] {
            assert!(xml.contains(&format!("name=\"{region}\"")), "{region}");
            assert!(
                xml.contains(&format!("mr=\"{region}\" vaddr=\"{}\"", hex_group(addr))),
                "{region}"
            );
        }
        let frame = u64::try_from(FRAME_BYTES).expect("frame bytes");
        assert!(xml.contains(&format!(
            "name=\"ladybird_bitmap\" size=\"{}\"",
            hex_group(frame)
        )));
        assert!(xml.contains(&format!(
            "mr=\"ladybird_control\" vaddr=\"{}\"",
            hex_group(CONTROL_VADDR)
        )));
        assert!(xml.contains(&format!(
            "mr=\"ladybird_bitmap\" vaddr=\"{}\"",
            hex_group(BITMAP_VADDR)
        )));
        assert!(REQUEST_VADDR >= BITMAP_VADDR + u64::try_from(FRAME_BYTES).expect("frame"));
        assert!(xml.contains(&format!(
            "mr=\"{REQUEST_REGION}\" vaddr=\"{}\"",
            hex_group(REQUEST_VADDR)
        )));
        assert!(xml.contains(&format!(
            "mr=\"{BODY_REGION}\" vaddr=\"{}\"",
            hex_group(BODY_VADDR)
        )));
    }

    fn assert_image_regions(xml: &str) {
        assert_eq!(
            IMAGE_VADDR,
            BODY_VADDR + u64::try_from(BODY_CAP).expect("body cap")
        );
        for (region, addr) in [
            (IMAGE_REGION, IMAGE_VADDR),
            (ENCODED_REGION, ENCODED_VADDR),
            (PIXEL_REGION, PIXEL_VADDR),
        ] {
            assert!(
                xml.contains(&format!("mr=\"{region}\" vaddr=\"{}\"", hex_group(addr))),
                "{region}"
            );
        }
    }

    fn assert_web_content_maps_only_the_shared_pages(xml: &str) {
        let web = domain(xml, "web_content");
        assert_eq!(web.matches("<map ").count(), 8);
        assert!(web.contains(&format!("mr=\"{IMAGE_REGION}\"")));
        assert!(web.contains(&format!("mr=\"{ENCODED_REGION}\"")));
        assert!(web.contains(&format!("mr=\"{PIXEL_REGION}\"")));
        assert!(web.contains("mr=\"ladybird_worker\""));
        assert!(web.contains("mr=\"ladybird_control\""));
        assert!(web.contains("mr=\"ladybird_bitmap\""));
        assert!(web.contains(&format!("mr=\"{REQUEST_REGION}\"")));
        assert!(web.contains(&format!("mr=\"{BODY_REGION}\"")));
        assert!(!web.contains("net_"));
        assert!(!web.contains("virtio"));
        assert!(!web.contains("gpu_"));
        assert!(!web.contains("serial_"));
        assert!(!web.contains("blk_"));
        assert!(!web.contains("<irq "));
        let decoder = domain(xml, "image_decoder");
        assert_eq!(decoder.matches("<map ").count(), 3);
        assert!(decoder.contains(&format!("mr=\"{IMAGE_REGION}\"")));
        assert!(decoder.contains(&format!("mr=\"{ENCODED_REGION}\"")));
        assert!(decoder.contains(&format!("mr=\"{PIXEL_REGION}\"")));
        assert!(!decoder.contains("net_"));
        assert!(!decoder.contains("virtio"));
        assert!(!decoder.contains("gpu_"));
        assert!(!decoder.contains("serial_"));
        assert!(!decoder.contains("<irq "));
    }

    fn assert_browser_ui_maps_the_client_regions(xml: &str) {
        let ui = domain(xml, "browser_ui");
        assert!(!ui.contains("virtio"));
        assert!(!ui.contains("gpu_driver"));
        assert!(!ui.contains("serial_mmio"));
        assert!(!ui.contains("net_"));
        for region in [
            "serial_tx_client_queue",
            "serial_tx_client_data",
            "serial_rx_client_queue",
            "serial_rx_client_data",
            "gpu_client_events",
            "gpu_client_req",
            "gpu_client_resp",
            "gpu_client_data",
            "ladybird_control",
            "ladybird_bitmap",
        ] {
            assert!(ui.contains(&format!("mr=\"{region}\"")), "{region}");
        }
        assert_eq!(ui.matches("<map ").count(), 10);
        assert!(!ui.contains(REQUEST_REGION));
        assert!(!ui.contains(BODY_REGION));
    }

    fn assert_request_server_maps_the_client_queues(xml: &str) {
        let request = domain(xml, "request_server");
        assert!(!request.contains("virtio"));
        assert!(!request.contains("serial_"));
        assert!(!request.contains("gpu_"));
        assert!(!request.contains("blk_"));
        assert!(!request.contains("<irq "));
        assert!(!request.contains("ladybird_control"));
        assert!(!request.contains("ladybird_bitmap"));
        for region in [
            "net_rx_client_free",
            "net_rx_client_active",
            "net_tx_client_free",
            "net_tx_client_active",
            "net_rx_client_data",
            "net_tx_data",
            REQUEST_REGION,
            BODY_REGION,
        ] {
            assert!(request.contains(&format!("mr=\"{region}\"")), "{region}");
        }
        assert_eq!(request.matches("<map ").count(), 8);
    }

    fn assert_request_binding() {
        let bytes = lerux_image::pd_binding_bytes("sddf-request-server", &[]).expect("binding");
        assert_eq!(bytes.len(), size_of::<lerux_sddf::net_client_config_t>());
        // SAFETY: the binding writer fills one `net_client_config_t`, which has no bool.
        let config =
            unsafe { net_image::net_config_from_bytes::<lerux_sddf::net_client_config_t>(&bytes) };
        assert_eq!(config.rx.id, REQUEST_NET_RX_CHANNEL);
        assert_eq!(config.tx.id, REQUEST_NET_TX_CHANNEL);
        assert!(lerux_sddf::net_config_check_magic(&bytes));
        let worker = lerux_image::pd_binding_bytes("sddf-web-worker", &[]).expect("worker");
        assert_eq!(worker, [lerux_ladybird_http::WEB_WORKER_FETCH_CHANNEL]);
    }

    fn assert_web_worker_maps_the_request_page(xml: &str) {
        let worker = domain(xml, "web_worker");
        assert_eq!(worker.matches("<map ").count(), 3);
        assert!(worker.contains("mr=\"ladybird_worker\""));
        assert!(worker.contains(&format!("mr=\"{REQUEST_REGION}\"")));
        assert!(worker.contains(&format!("mr=\"{BODY_REGION}\"")));
        assert!(!worker.contains("net_"));
        assert!(!worker.contains("virtio"));
        assert!(!worker.contains("gpu_"));
        assert!(!worker.contains("serial_"));
        assert!(!worker.contains("<irq "));
    }

    fn domain<'a>(xml: &'a str, name: &str) -> &'a str {
        let at = xml
            .find(&format!("name=\"{name}\""))
            .unwrap_or_else(|| panic!("{name}"));
        let end = xml[at..]
            .find("</protection_domain>")
            .unwrap_or_else(|| panic!("{name} end"))
            + at;
        &xml[at..end]
    }
}
