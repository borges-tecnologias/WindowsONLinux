//! Cores do app. Ficam acima do tema do GNOME, que pode impor as dele a todos os programas.
use crate::config::Tema;
use adw::{gdk, gtk};

/// fundo, barra, cartão, botão, texto, borda, ligado
fn paleta(tema: Tema) -> [&'static str; 7] {
    match tema {
        Tema::Preto => [
            "#1b1b1d", "#222225", "#262629", "#36363a", "#f2f2f3", "#343438", "#4cc38a",
        ],
        Tema::Branco => [
            "#fafafa", "#ffffff", "#ffffff", "#e8e8ea", "#1d1d1f", "#dcdce0", "#1c8f58",
        ],
    }
}

fn css(tema: Tema) -> String {
    let [fundo, barra, cartao, botao, texto, borda, ligado] = paleta(tema);
    format!(
        ":root {{
            --window-bg-color: {fundo}; --window-fg-color: {texto};
            --view-bg-color: {cartao}; --view-fg-color: {texto};
            --headerbar-bg-color: {barra}; --headerbar-fg-color: {texto};
            --card-bg-color: {cartao}; --card-fg-color: {texto};
            --dialog-bg-color: {barra}; --dialog-fg-color: {texto};
            --popover-bg-color: {barra}; --popover-fg-color: {texto};
        }}
        window.background, preferencespage, scrolledwindow > viewport, statuspage {{
            background-color: {fundo}; color: {texto};
        }}
        headerbar, toolbarview > .bottom-bar, toolbarview > .top-bar {{
            background: {barra}; color: {texto}; border-color: {borda}; box-shadow: none;
        }}
        popover > contents, dialog .background, dialog sheet, window.dialog {{
            background: {barra}; color: {texto}; border-color: {borda};
        }}
        list.boxed-list, list.boxed-list > row {{
            background-color: {cartao}; color: {texto}; border-color: {borda};
        }}
        label, image, entry, text, spinbutton, modelbutton {{ color: inherit; }}
        headerbar button:not(.minimize):not(.maximize):not(.close) {{ color: {texto}; }}
        button.pill {{ padding: 8px 24px; }}
        button.pill:not(.suggested-action) {{ background: {botao}; color: {texto}; }}
        button.pill:not(.suggested-action):hover {{ background: {borda}; }}
        spinbutton button {{ background: {botao}; color: {texto}; }}
        switch:not(:checked) {{ background: {borda}; }}
        button.text-button:not(.suggested-action):not(.destructive-action) {{
            background: {botao}; color: {texto};
        }}
        button.text-button:not(.suggested-action):not(.destructive-action):hover {{
            background: {borda};
        }}
        .painel headerbar, .painel toolbarview > .top-bar, .painel toolbarview > .bottom-bar {{
            background: {fundo};
        }}
        .painel headerbar button.flat label {{ font-weight: 500; }}
        .painel toolbarview > .bottom-bar {{ border-top: 1px solid {borda}; }}
        .painel .grupo {{ font-weight: 600; opacity: 0.7; margin: 16px 0 10px; }}
        .painel flowboxchild {{
            padding: 14px 8px; border-radius: 12px; transition: background-color 150ms ease-out;
        }}
        .painel .ferramentas > flowboxchild {{
            padding: 11px 14px; background-color: {cartao}; box-shadow: inset 0 0 0 1px {borda};
        }}
        .painel flowboxchild:hover {{ background-color: mix({cartao}, {texto}, 0.07); }}
        .painel flowboxchild:active {{ background-color: mix({cartao}, {texto}, 0.13); }}
        .painel flowboxchild:focus-visible {{
            outline: 2px solid var(--accent-color); outline-offset: -2px;
        }}
        .painel .luz {{
            min-width: 8px; min-height: 8px; border-radius: 4px; background: alpha({texto}, 0.4);
        }}
        .painel .luz.ligada {{ background: {ligado}; }}"
    )
}

thread_local! {
    static CORES: gtk::CssProvider = {
        let cores = gtk::CssProvider::new();
        if let Some(tela) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&tela, &cores, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
        }
        cores
    };
}

pub fn aplicar(tema: Tema) {
    adw::StyleManager::default().set_color_scheme(match tema {
        Tema::Preto => adw::ColorScheme::ForceDark,
        Tema::Branco => adw::ColorScheme::ForceLight,
    });
    CORES.with(|cores| cores.load_from_data(&css(tema)));
}
