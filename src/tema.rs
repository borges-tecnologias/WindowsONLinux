//! Cores do app. Ficam acima do tema do GNOME, que pode impor as dele a todos os programas.
use crate::config::Tema;
use adw::{gdk, gtk};

/// fundo, barra, cartão, botão, texto, borda
fn paleta(tema: Tema) -> [&'static str; 6] {
    match tema {
        Tema::Preto => [
            "#1b1b1d", "#222225", "#262629", "#36363a", "#f2f2f3", "#343438",
        ],
        Tema::Branco => [
            "#fafafa", "#ffffff", "#ffffff", "#e8e8ea", "#1d1d1f", "#dcdce0",
        ],
    }
}

fn css(tema: Tema) -> String {
    let [fundo, barra, cartao, botao, texto, borda] = paleta(tema);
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
        }}"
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
