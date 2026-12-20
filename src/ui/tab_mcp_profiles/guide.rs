use super::render_back_header;
use crate::core::mcp::McpProfile;
use crate::ui::icons::semibold;
use crate::ui::state::{AppState, McpClientTab, McpRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{paint_status_badge, small_secondary_btn};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2,
};

pub(super) fn render_mcp_connect_guide(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    if render_back_header(ui, pal, "Conectar tu IA", |ui| {
        let (_, _, is_public) = state.mcp_urls(profile);
        let badge = if is_public && state.is_tunnel_running() {
            "Túnel activo"
        } else if state.is_server_running() {
            "Solo local"
        } else {
            "Servidor detenido"
        };
        paint_status_badge(ui, badge, state.is_server_running(), pal);
    }) {
        state.mcp_right_view = McpRightView::Overview;
        return;
    }

    ui.add_space(8.0);
    let (endpoint_url, _, _) = state.mcp_urls(profile);
    let local_port = state
        .running_server
        .as_ref()
        .map(|s| s.port)
        .unwrap_or(state.config.port);
    let slug_key = profile
        .name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let server_key = if slug_key.is_empty() {
        "ftp-for-ai".to_string()
    } else {
        slug_key
    };

    // Selector de cliente IA (Claude Web, ChatGPT, Gemini / CLI, Local Stdio, Tailscale)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let tabs = [
            (McpClientTab::ClaudeWeb, "Claude Web"),
            (McpClientTab::ChatGpt, "ChatGPT"),
            (McpClientTab::GeminiCli, "Gemini / CLI"),
            (McpClientTab::LocalStdio, "Local Stdio"),
            (McpClientTab::TailscaleSetup, "Tailscale"),
        ];
        for (tab, lbl) in tabs {
            let active = state.mcp_client_tab == tab;
            if client_tab_pill(ui, pal, lbl, active) {
                state.mcp_client_tab = tab;
            }
        }
    });

    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .id_salt("mcp_guide_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match state.mcp_client_tab {
                McpClientTab::ClaudeWeb => {
                    guide_callout_box(
                        ui,
                        pal,
                        "Funciona con Claude Web (claude.ai) y Claude Desktop mediante Custom Connectors sobre Streamable HTTP.",
                    );
                    ui.add_space(10.0);
                    guide_step_row(
                        ui,
                        pal,
                        "1.",
                        "Abre claude.ai → perfil → Settings → Connectors → Add custom connector.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "2.",
                        &format!(
                            "Pon el nombre '{}' y pega tu Link MCP limpio en Remote MCP Server URL.",
                            profile.name
                        ),
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "3.",
                        "Deja OAuth Client ID / Secret vacíos y pulsa Add / Connect. En la ventana OAuth 2.1 aprueba con tu Token MCP.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "4.",
                        &format!(
                            "Abre un chat nuevo, asegúrate de que '{}' esté activo en el menú de herramientas y envía el prompt de prueba.",
                            profile.name
                        ),
                    );
                }
                McpClientTab::ChatGpt => {
                    guide_callout_box(
                        ui,
                        pal,
                        "Funciona con ChatGPT Web (chatgpt.com) Connectors / Apps usando OAuth 2.1 + PKCE o cabecera Bearer.",
                    );
                    ui.add_space(10.0);
                    guide_step_row(
                        ui,
                        pal,
                        "1.",
                        "Abre chatgpt.com → Settings → Apps & Connectors (activa Developer Mode en Advanced si te lo pide).",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "2.",
                        &format!(
                            "Pulsa Create / Add MCP Server, nómbralo '{}' y pega el Link MCP de abajo:",
                            profile.name
                        ),
                    );
                    let url_key = format!("mcp_gpt_url_{}", profile.id);
                    guide_code_box(
                        state,
                        ctx,
                        ui,
                        pal,
                        "MCP Server URL",
                        &endpoint_url,
                        "Copiar URL",
                        &url_key,
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "3.",
                        "En Authentication elige OAuth (autodescubrimiento OAuth 2.1) y aprueba una vez con tu Token MCP.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "4.",
                        &format!(
                            "Activa '{}' en el chat y pruébalo con el prompt de abajo.",
                            profile.name
                        ),
                    );
                }
                McpClientTab::GeminiCli => {
                    guide_step_row(
                        ui,
                        pal,
                        "1.",
                        "Gemini Web / Stitch: abre Integrations / MCP Connectors → Add MCP Server, pega el Link MCP (Streamable HTTP) y guarda.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "2.",
                        "Encadenado fluido: si el cliente pide confirmación en cada llamada de escritura o shell, ajusta 'Auto-Approve Hints' en Seguridad y permisos.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "3.",
                        "Gemini CLI / Antigravity: agrega este bloque a ~/.gemini/settings.json (funciona en localhost o con túnel).",
                    );
                    let snippet = format!(
                        "{{\n  \"mcpServers\": {{\n    \"{server_key}\": {{\n      \"httpUrl\": \"{endpoint_url}\",\n      \"headers\": {{\n        \"Authorization\": \"Bearer <TU_TOKEN_MCP>\"\n      }}\n    }}\n  }}\n}}"
                    );
                    let cp_key = format!("mcp_gemini_json_{}", profile.id);
                    guide_code_box(
                        state,
                        ctx,
                        ui,
                        pal,
                        "~/.gemini/settings.json snippet",
                        &snippet,
                        "Copiar JSON",
                        &cp_key,
                    );
                }
                McpClientTab::LocalStdio => {
                    let local_url = format!("http://127.0.0.1:{local_port}{}", profile.endpoint_path());
                    guide_callout_box(
                        ui,
                        pal,
                        "Configuración local directa para Claude Desktop, Cursor, Windsurf y VS Code. Conecta directo a 127.0.0.1 sin pasar por internet y respeta Folder Jail y los archivos ocultos.",
                    );
                    ui.add_space(10.0);
                    let snippet = format!(
                        "{{\n  \"mcpServers\": {{\n    \"{server_key}\": {{\n      \"url\": \"{local_url}\",\n      \"headers\": {{\n        \"Authorization\": \"Bearer <TU_TOKEN_MCP>\"\n      }}\n    }}\n  }}\n}}"
                    );
                    let cp_key = format!("mcp_local_json_{}", profile.id);
                    guide_code_box(
                        state,
                        ctx,
                        ui,
                        pal,
                        "claude_desktop_config.json / mcp.json",
                        &snippet,
                        "Copiar JSON",
                        &cp_key,
                    );
                }
                McpClientTab::TailscaleSetup => {
                    guide_callout_box(
                        ui,
                        pal,
                        "¿Por qué Tailscale Funnel? Las IAs web requieren una dirección https://. Tailscale Funnel le da a tu PC una URL HTTPS permanente (plan personal gratuito, sobrevive reinicios y sin bloqueos).",
                    );
                    ui.add_space(10.0);
                    guide_step_row(
                        ui,
                        pal,
                        "1.",
                        "Instala Tailscale desde tailscale.com/download e inicia sesión (Google, GitHub o Microsoft).",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "2.",
                        "Abre login.tailscale.com/admin/dns y activa MagicDNS y HTTPS Certificates.",
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "3.",
                        "Ejecuta esto una sola vez en tu terminal (abre el enlace que muestre Tailscale si pide habilitar Funnel):",
                    );
                    let cmd = format!("tailscale funnel --bg {local_port}");
                    let cp_key = format!("mcp_ts_cmd_{}", profile.id);
                    guide_code_box(
                        state,
                        ctx,
                        ui,
                        pal,
                        "Terminal",
                        &cmd,
                        "Copiar",
                        &cp_key,
                    );
                    guide_step_row(
                        ui,
                        pal,
                        "4.",
                        "Pulsa 'Exponer a red' → Tailscale Funnel en la vista del perfil. Tu URL permanente https://<pc>.<tailnet>.ts.net/mcp/... aparecerá automáticamente.",
                    );
                }
            }

            ui.add_space(10.0);
            let test_prompt =
                "Lista los archivos en mi carpeta de proyecto activa y resume qué hace este proyecto.";
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Primer prompt de prueba:")
                                .font(semibold(11.5))
                                .color(pal.accent_on_soft),
                        );
                        ui.label(
                            RichText::new(format!("“{test_prompt}”"))
                                .size(11.5)
                                .color(pal.on_surface),
                        );
                    });
                    ui.add_space(8.0);
                    let cp_key = format!("mcp_prompt_{}", profile.id);
                    let copied = state.is_copied(&cp_key);
                    if small_secondary_btn(
                        ui,
                        pal,
                        if copied {
                            "Prompt copiado"
                        } else {
                            "Copiar prompt"
                        },
                        120.0,
                        28.0,
                    ) {
                        state.copy_text(ctx, &cp_key, test_prompt);
                    }
                });
        });
}

fn guide_callout_box(ui: &mut egui::Ui, pal: &ThemePalette, text: &str) {
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(11.5).color(pal.on_surface_muted));
        });
}

fn guide_step_row(ui: &mut egui::Ui, pal: &ThemePalette, num: &str, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(num)
                .font(semibold(12.0))
                .color(pal.accent_on_soft),
        );
        ui.label(RichText::new(text).size(11.8).color(pal.on_surface));
    });
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
fn guide_code_box(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    header: &str,
    code: &str,
    copy_label: &str,
    copy_key: &str,
) {
    let copied = state.is_copied(copy_key);
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(header)
                        .size(10.5)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if small_secondary_btn(
                        ui,
                        pal,
                        if copied { "Copiado" } else { copy_label },
                        94.0,
                        24.0,
                    ) {
                        state.copy_text(ctx, copy_key, code);
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(code)
                    .font(FontId::monospace(11.0))
                    .color(pal.accent_on_soft),
            );
        });
    ui.add_space(8.0);
}


fn client_tab_pill(ui: &mut egui::Ui, pal: &ThemePalette, label: &str, active: bool) -> bool {
    let gal = ui.painter().layout_no_wrap(
        label.to_string(),
        semibold(11.5),
        if active {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    let (r, resp) = ui.allocate_exact_size(Vec2::new(gal.size().x + 20.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if active {
        pal.accent_soft
    } else if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let border = if active { pal.accent_border } else { pal.outline };
    ui.painter()
        .rect(r, CornerRadius::same(8), bg, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().galley(
        Pos2::new(r.center().x - gal.size().x * 0.5, r.center().y - gal.size().y * 0.5),
        gal,
        if active {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    resp.clicked()
}

