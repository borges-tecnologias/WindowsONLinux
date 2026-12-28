//! Ícone na barra superior do Ubuntu, pelo protocolo StatusNotifierItem, que o GTK4 não oferece.
use adw::glib::{self, Variant};
use adw::{gio, prelude::*};
use anyhow::{Context, Result};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

const XML: &str = r#"<node>
<interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
</interface>
<interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
    <method name="GetLayout">
        <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
        <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
        <arg type="ai" direction="in"/><arg type="as" direction="in"/>
        <arg type="a(ia{sv})" direction="out"/>
    </method>
    <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
    <method name="Event">
        <arg type="i" direction="in"/><arg type="s" direction="in"/>
        <arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
</interface>
</node>"#;
const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/Menu";
const VIGIA: &str = "org.kde.StatusNotifierWatcher";

type Propriedades = HashMap<&'static str, Variant>;

/// O item 0 é a raiz; os outros seguem a ordem de `itens`.
fn propriedades(itens: &[&str], id: i32) -> Propriedades {
    match usize::try_from(id - 1).ok().and_then(|i| itens.get(i)) {
        Some(rotulo) => [("label", rotulo.to_variant())].into(),
        None => [("children-display", "submenu".to_variant())].into(),
    }
}

fn menu(itens: &[&str]) -> Variant {
    let filhos: Vec<Variant> = (1..=itens.len() as i32)
        .map(|id| (id, propriedades(itens, id), Vec::<Variant>::new()).to_variant())
        .collect();
    (1u32, (0i32, propriedades(itens, 0), filhos)).to_variant()
}

/// Mostra o ícone. Um clique abre o menu; dois cliques valem pelo primeiro item.
/// `visivel` diz se o Ubuntu está mostrando o ícone.
pub fn criar(
    barramento: &gio::DBusConnection,
    itens: &'static [&'static str],
    escolher: impl Fn(usize) + 'static,
    visivel: Rc<Cell<bool>>,
) -> Result<()> {
    let xml = gio::DBusNodeInfo::for_xml(XML)?;
    let interface = |nome| xml.lookup_interface(nome).context("interface ausente");
    let escolher = Rc::new(escolher);
    barramento
        .register_object(ITEM, &interface("org.kde.StatusNotifierItem")?)
        .method_call({
            let escolher = escolher.clone();
            move |_, _, _, _, _, _, chamada| {
                chamada.return_value(None);
                escolher(0);
            }
        })
        .property(|_, _, _, _, nome| match nome {
            "Category" => "SystemServices".to_variant(),
            "Id" => "windows".to_variant(),
            "Title" => "Windows".to_variant(),
            "Status" => "Active".to_variant(),
            "IconName" => crate::painel::ID.to_variant(),
            "Menu" => glib::variant::ObjectPath::try_from(MENU)
                .expect("caminho fixo")
                .to_variant(),
            _ => false.to_variant(),
        })
        .build()?;
    barramento
        .register_object(MENU, &interface("com.canonical.dbusmenu")?)
        .method_call(move |_, _, _, _, metodo, dados, chamada| match metodo {
            "GetLayout" => chamada.return_value(Some(&menu(itens))),
            "GetGroupProperties" => {
                let ids = dados.child_value(0).get::<Vec<i32>>().unwrap_or_default();
                let todas: Vec<_> = ids
                    .into_iter()
                    .map(|id| (id, propriedades(itens, id)))
                    .collect();
                chamada.return_value(Some(&(todas,).to_variant()));
            }
            "AboutToShow" => chamada.return_value(Some(&(false,).to_variant())),
            _ => {
                chamada.return_value(None);
                let id = dados.child_value(0).get::<i32>().unwrap_or_default();
                if dados.child_value(1).str() == Some("clicked") && id > 0 {
                    escolher(id as usize - 1);
                }
            }
        })
        .property(|_, _, _, _, nome| match nome {
            "Version" => 3u32.to_variant(),
            _ => "normal".to_variant(),
        })
        .build()?;
    // O Ubuntu esquece os ícones quando a extensão que os mostra reinicia.
    let sumiu = visivel.clone();
    gio::bus_watch_name_on_connection(
        barramento,
        VIGIA,
        gio::BusNameWatcherFlags::NONE,
        move |barramento, _, _| {
            let visivel = visivel.clone();
            barramento.call(
                Some(VIGIA),
                "/StatusNotifierWatcher",
                VIGIA,
                "RegisterStatusNotifierItem",
                Some(&(ITEM,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
                move |resposta| visivel.set(resposta.is_ok()),
            );
        },
        move |_, _| sumiu.set(false),
    );
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn menu_tem_o_formato_do_protocolo() {
        let m = menu(&["Mostrar", "Sair"]);
        assert_eq!(m.type_().as_str(), "(u(ia{sv}av))");
        let filhos = m.child_value(1).child_value(2);
        assert_eq!(filhos.n_children(), 2);
        let sair = filhos.child_value(1).as_variant().unwrap();
        assert_eq!(sair.child_value(0).get::<i32>(), Some(2));
        assert!(sair.to_string().contains("Sair"));
    }
}
