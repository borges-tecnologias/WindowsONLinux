//! Cores do app. Ficam acima do tema do GNOME, que pode impor as dele a todos os programas.
use crate::config::Tema;
use adw::{gdk, gtk};

/// fundo, barra, cartão, botão, texto, borda, ligado, topo e base do degradê, desligar
fn paleta(tema: Tema) -> [&'static str; 10] {
    match tema {
        Tema::Preto => [
            "#343438", "#3a3a3f", "#46464c", "#56565d", "#f4f4f5", "#55555c", "#5bd199", "#404046",
            "#2e2e32", "#ff6961",
        ],
        Tema::Branco => [
            "#fafafa", "#ffffff", "#ffffff", "#e8e8ea", "#1d1d1f", "#dcdce0", "#1c8f58", "#ffffff",
            "#ececf0", "#d32f2f",
        ],
    }
}

fn css(tema: Tema) -> String {
    let [
        fundo,
        barra,
        cartao,
        botao,
        texto,
        borda,
        ligado,
        topo,
        base,
        desligar,
    ] = paleta(tema);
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
        window.painel.background {{ background: linear-gradient(to bottom, {topo}, {base}); }}
        .painel headerbar, .painel toolbarview > .top-bar, .painel toolbarview > .bottom-bar,
        .painel scrolledwindow > viewport, .painel statuspage {{
            background: transparent;
        }}
        .painel headerbar button.flat label {{ font-weight: 500; }}
        .painel toolbarview > .bottom-bar {{ border-top: 1px solid {borda}; }}
        .painel .grupo {{ font-weight: 600; opacity: 0.7; margin: 20px 0 12px; }}
        .painel flowboxchild {{
            padding: 18px 8px; border-radius: 12px; transition: background-color 150ms ease-out;
        }}
        .painel .ferramentas > flowboxchild {{
            padding: 14px 16px; background-color: {cartao}; box-shadow: inset 0 0 0 1px {borda};
        }}
        .painel flowboxchild:hover {{ background-color: mix({cartao}, {texto}, 0.07); }}
        .painel flowboxchild:active {{ background-color: mix({cartao}, {texto}, 0.13); }}
        .painel flowboxchild:focus-visible {{
            outline: 2px solid var(--accent-color); outline-offset: -2px;
        }}
        .painel .luz {{
            min-width: 8px; min-height: 8px; border-radius: 4px; background: alpha({texto}, 0.4);
        }}
        .painel .luz.ligada {{ background: {ligado}; }}
        .painel button.cortar, .painel button.cortar image {{ color: {desligar}; }}
        .painel .cartao {{
            padding: 16px 18px; border-radius: 16px; box-shadow: inset 0 0 0 1px {borda};
            background: linear-gradient(to bottom right, mix({cartao}, var(--tom), 0.16), {cartao} 60%);
        }}
        .cartao.processador {{ --tom: #4a90e2; }}
        .cartao.memoria {{ --tom: #a06be0; }}
        .cartao.disco {{ --tom: #e39a2d; }}
        .cartao.sistema {{ --tom: {ligado}; }}
        .cartao .simbolo {{
            padding: 8px; border-radius: 10px; color: var(--tom); background: alpha(var(--tom), 0.18);
        }}
        .cartao .nome {{ font-weight: 600; opacity: 0.8; }}
        .cartao .valor {{ font-size: 26px; font-weight: 700; }}
        .cartao .percentual {{ font-size: 18px; font-weight: 600; opacity: 0.75; }}
        .cartao .detalhe {{ font-size: 13px; opacity: 0.75; }}
        .cartao .grafico {{ color: var(--tom); }}
        .cartao progressbar trough {{
            min-height: 6px; border-radius: 3px; background: alpha({texto}, 0.14);
        }}
        .cartao progressbar progress {{
            min-height: 6px; border-radius: 3px; background: var(--tom);
        }}
        window.barra {{ background: transparent; }}
        .barra .corpo {{
            padding: 10px 14px 10px 20px; border-radius: 18px;
            background: alpha({fundo}, 0.82); border: 1px solid alpha({texto}, 0.14);
        }}
        .barra label {{ color: {texto}; font-size: 13px; }}
        .barra .titulo {{ opacity: 0.7; }}
        .barra .grafico {{ color: {ligado}; }}
        .barra progressbar trough {{
            min-height: 4px; border-radius: 2px; background: alpha({texto}, 0.18);
        }}
        .barra progressbar progress {{
            min-height: 4px; border-radius: 2px; background: {ligado};
        }}
        .barra .luz {{
            min-width: 8px; min-height: 8px; border-radius: 4px; background: alpha({texto}, 0.4);
        }}
        .barra .luz.ligada {{ background: {ligado}; }}
        .barra .luz.pausada {{ background: #e5a50a; }}
        .barra button {{ padding: 6px 8px; border-radius: 10px; color: {texto}; }}
        .barra button label {{ font-size: 11px; }}"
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
