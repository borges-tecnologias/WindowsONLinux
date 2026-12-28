// No Wayland, só o GNOME sabe onde estão as janelas e o mouse. Responde apenas dois sim ou não, sem dizer quais janelas.
import Gio from 'gi://Gio';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const INTERFACE = `<node><interface name="br.janela.Barra">
<method name="Estado"><arg type="b" name="coberta" direction="out"/><arg type="b" name="mouse" direction="out"/></method>
</interface></node>`;
const TITULO = 'Windows — Barra';

export default class Barra extends Extension {
    enable() {
        this._objeto = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._objeto.export(Gio.DBus.session, '/br/janela/Barra');
    }

    disable() {
        this._objeto.unexport();
        this._objeto = null;
    }

    Estado() {
        const janelas = global.workspace_manager.get_active_workspace().list_windows();
        const barra = janelas.find(j => j.title === TITULO);
        if (!barra)
            return [false, false];
        const area = barra.get_frame_rect();
        // Fora do Dock ficam os ícones da área de trabalho, os widgets e a própria barra.
        const coberta = janelas.some(j => !j.minimized && !j.skip_taskbar && j.get_frame_rect().overlap(area));
        const [x, y] = global.get_pointer();
        const mouse = x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
        return [coberta, mouse];
    }
}
