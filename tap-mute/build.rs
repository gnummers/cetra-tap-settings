fn main() {
    println!("cargo:rerun-if-changed=icons");
    winresource::WindowsResource::new()
        .set_icon_with_id("icons/app.ico", "1")
        .set_icon_with_id("icons/live.ico", "2")
        .set_icon_with_id("icons/muted.ico", "3")
        .set("ProductName", "Cetra Tap Mute")
        .set("FileDescription", "Cetra Tap Mute")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#,
        )
        .compile()
        .expect("could not embed the icons");
}
