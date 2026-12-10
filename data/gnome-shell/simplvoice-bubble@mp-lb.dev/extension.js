// Loader for the simplvoice bubble. GNOME Shell only loads extension.js at login,
// so the bubble itself lives in bubble.js and bubble.css, which this loader
// reloads whenever they change on disk. Updates then apply without a logout.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const WATCHED = new Set(['bubble.js', 'bubble.css']);

export default class SimplvoiceBubbleExtension extends Extension {
    enable() {
        this._generation = 0;
        this._monitor = this.dir.monitor_directory(Gio.FileMonitorFlags.WATCH_MOVES, null);
        this._monitor.connect('changed', (_m, file, other) => {
            if (WATCHED.has(file?.get_basename()) || WATCHED.has(other?.get_basename()))
                this._scheduleReload();
        });
        this._load();
    }

    disable() {
        this._generation++;
        if (this._debounce)
            GLib.source_remove(this._debounce);
        this._debounce = 0;
        this._monitor?.cancel();
        this._monitor = null;
        this._unload();
    }

    _scheduleReload() {
        if (this._debounce)
            GLib.source_remove(this._debounce);
        this._debounce = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
            this._debounce = 0;
            this._unload();
            this._load();
            return GLib.SOURCE_REMOVE;
        });
    }

    async _load() {
        const generation = ++this._generation;
        const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
        const stylesheet = this.dir.get_child('bubble.css');
        let module;
        try {
            // A fresh query string makes GJS evaluate the current file.
            module = await import(`./bubble.js?v=${GLib.get_monotonic_time()}`);
        } catch (e) {
            console.error(`simplvoice bubble: failed to load bubble.js: ${e.message}`);
            return;
        }
        if (generation !== this._generation)
            return; // Disabled or superseded while importing.
        try {
            theme.load_stylesheet(stylesheet);
            this._stylesheet = stylesheet;
            this._bubble = new module.Bubble();
        } catch (e) {
            console.error(`simplvoice bubble: failed to start: ${e.message}`);
            this._unload();
        }
    }

    _unload() {
        this._bubble?.destroy();
        this._bubble = null;
        if (this._stylesheet)
            St.ThemeContext.get_for_stage(global.stage).get_theme().unload_stylesheet(this._stylesheet);
        this._stylesheet = null;
    }
}
