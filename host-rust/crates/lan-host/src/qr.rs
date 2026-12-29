use lan_protocol::pairing::PairingUri;
use qrcode::render::unicode;
use qrcode::QrCode;

pub fn pairing_uri(host: &str, port: u16, pin: &str) -> String {
    PairingUri::new(host, port, pin).to_uri()
}

/// Render a QR code with Unicode half-blocks so it can be scanned from the
/// Windows console.
pub fn render_qr(payload: &str) -> String {
    match QrCode::new(payload.as_bytes()) {
        Ok(code) => code
            .render::<unicode::Dense1x2>()
            .dark_color(unicode::Dense1x2::Light)
            .light_color(unicode::Dense1x2::Dark)
            .quiet_zone(true)
            .build(),
        Err(err) => format!("(无法生成二维码: {err})"),
    }
}

pub fn print_banner(
    host_name: &str,
    ips: &[String],
    port: u16,
    pin: &str,
    encoder: &str,
    capture: &str,
) {
    let primary = ips.first().cloned().unwrap_or_else(|| "127.0.0.1".into());
    let uri = pairing_uri(&primary, port, pin);
    println!();
    println!("============================================================");
    println!("  局域网高清远控  ·  Windows Host");
    println!("============================================================");
    println!("  主机名称 : {host_name}");
    println!("  采集方式 : {capture}");
    println!("  编码器   : {encoder}");
    println!("  端口     : {port}");
    println!("  配对 PIN : {pin}");
    println!("  局域网地址:");
    for ip in ips {
        println!("    http://{ip}:{port}");
        println!("    {}", pairing_uri(ip, port, pin));
    }
    println!();
    println!("  用手机扫描下方二维码即可一步连接：");
    println!("{}", render_qr(&uri));
    println!("  配对链接: {uri}");
    println!("============================================================");
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_renders_non_empty() {
        let uri = pairing_uri("192.168.1.8", 17890, "123456");
        let art = render_qr(&uri);
        assert!(art.lines().count() > 8);
    }
}
