set -euo pipefail
out="$NODALIA_LAUNCHER_SNAPSHOTS/$APP.png"
features=nodalia-cloud-ui/visual-fixtures
case "$APP" in
nodalia-launcher)
  file=crates/ui-egui/tests/ui.rs
  sed -i 's/1180.0, 1200.0/1380.0, 890.0/; /l.ui(ui, .mut HeaderHost(bar));/a\                nodalia_cloud_ui::copies::fixture::preview(ui, "");' "$file"
  cat >> "$file" <<'RS'

#[test]
fn cloud_picker_visual() {
    for (theme, name) in [(egui::Theme::Light, "launcher-light"), (egui::Theme::Dark, "launcher-dark")] {
        let (mut h, _) = harness(ViewMode::Grid, theme, false);
        h.run_steps(10);
        snapshot(&mut h, name);
    }
}
RS
  cargo test --locked -p nodalia-launcher-ui-egui --features "$features" --test ui cloud_picker_visual
  ;;
letra|lamina|celdas)
  case "$APP" in
    letra) ext=docx; example=ui_shot; printf '{"ppp":1.25}\n{"steps":12}\n{"shot":"%s"}\n' "$out" > ../sample.jsonl; args=(../sample.jsonl);;
    celdas) ext=xlsx; example=snapshot; args=(--sample sales --scale 1.25 --language es --window-controls "$out");;
    lamina) ext=pptx; example=snapshot; args=(--sample --scale 1.25 --spanish --dark "$out");;
  esac
  sed -i "/app.ui(ui);/a\\                nodalia_cloud_ui::copies::fixture::preview(ui, \"$ext\");" "crates/ui-egui/examples/$example.rs"
  cargo run --locked -p "$APP-ui-egui" --features "$features" --example "$example" -- "${args[@]}"
  ;;
esac
