// Recording bubble for simplvoice on GNOME, which doesn't let apps draw
// overlays (no Layer Shell protocol). It reads simplvoice's runtime files
// in $XDG_RUNTIME_DIR/simplvoice: `state` (idle, recording, transcribing, ...),
// `audio.sock` (16-byte level frames at 100 Hz) and `outcome.json` (how the
// last dictation ended, written just before the state returns to idle).
import Cairo from 'cairo';
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import PangoCairo from 'gi://PangoCairo';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const FRAME_BYTES = 16;
const BARS = 32;
const FRAMES_PER_BAR = 4; // 40 ms of audio per bar.
const FLOOR_DB = -60;
const BOTTOM_GAP = 24;
const FADE_MS = 160;
const SHIMMER_SECS = 1.6;
const OUTCOME_MAX_AGE_MS = 10000;
const DONE_TEXT = 'Copied to clipboard';
// How each outcome is shown: text, badge style and icon, and how long it stays.
const OUTCOMES = {
    no_speech: {text: 'No speech detected', badge: 'muted', icon: 'microphone-disabled-symbolic', holdMs: 1400},
    empty: {text: 'No speech detected', badge: 'muted', icon: 'microphone-disabled-symbolic', holdMs: 1400},
    error: {text: "Couldn't transcribe", badge: 'error', icon: 'dialog-warning-symbolic', holdMs: 2400},
    output_failed: {text: "Couldn't deliver text", badge: 'error', icon: 'dialog-warning-symbolic', holdMs: 2400},
};

export class Bubble {
    constructor() {
        this._dir = Gio.File.new_for_path(GLib.build_filenamev([GLib.get_user_runtime_dir(), 'simplvoice']));
        this._levels = new Array(BARS).fill(0);
        this._pending = [];
        this._state = 'idle';
        this._text = {value: '', shimmer: false};
        this._buildUi();
        this._monitor = this._dir.monitor_directory(Gio.FileMonitorFlags.WATCH_MOVES, null);
        this._monitor.connect('changed', (_m, file, other) => {
            if (file?.get_basename() === 'state' || other?.get_basename() === 'state')
                this._readState();
        });
        this._readState();
    }

    destroy() {
        this._releaseEscape();
        this._monitor?.cancel();
        this._monitor = null;
        this._actor?.destroy();
        this._actor = null;
    }

    _buildUi() {
        this._actor = new St.Widget({
            style_class: 'simplvoice-bubble',
            layout_manager: new Clutter.BinLayout(),
            reactive: true,
            opacity: 0,
            visible: false,
        });

        this._recRow = new St.BoxLayout({style_class: 'simplvoice-bubble-rec', x_expand: true});
        const dot = new St.Widget({style_class: 'simplvoice-bubble-dot', y_align: Clutter.ActorAlign.CENTER});
        this._meter = new St.DrawingArea({
            style_class: 'simplvoice-bubble-meter',
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._meter.connect('repaint', area => this._paintMeter(area));
        this._stop = new St.Button({
            style_class: 'simplvoice-bubble-stop',
            can_focus: false,
            y_align: Clutter.ActorAlign.CENTER,
            child: new St.Widget({
                style_class: 'simplvoice-bubble-stop-square',
                x_align: Clutter.ActorAlign.CENTER,
                y_align: Clutter.ActorAlign.CENTER,
            }),
        });
        this._stop.connect('clicked', () => this._run(['stop']));
        this._recRow.add_child(dot);
        this._recRow.add_child(this._meter);
        this._recRow.add_child(this._stop);

        this._statusRow = new St.BoxLayout({
            style_class: 'simplvoice-bubble-status',
            x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER,
            opacity: 0,
        });
        this._badgeIcon = new St.Icon({style_class: 'simplvoice-bubble-badge-icon'});
        this._badge = new St.Bin({
            style_class: 'simplvoice-bubble-badge',
            y_align: Clutter.ActorAlign.CENTER,
            child: this._badgeIcon,
            visible: false,
        });
        this._badge.set_pivot_point(0.5, 0.5);
        this._label = new St.DrawingArea({style_class: 'simplvoice-bubble-text', y_align: Clutter.ActorAlign.CENTER});
        this._label.connect('repaint', area => this._paintText(area));
        this._statusRow.add_child(this._badge);
        this._statusRow.add_child(this._label);

        this._actor.add_child(this._recRow);
        this._actor.add_child(this._statusRow);
        // The shell can destroy chrome on shutdown without calling destroy().
        this._actor.connect('destroy', () => {
            this._clearTimers();
            this._disconnect();
            this._releaseEscape();
            this._actor = null;
        });
        Main.layoutManager.addTopChrome(this._actor);
    }

    // State handling.

    _readState() {
        // Reads run on GIO's thread pool and can finish out of order when the
        // state changes quickly (recording, transcribing, idle within a few
        // milliseconds), so only the newest read may set the state.
        const read = this._stateReads = (this._stateReads ?? 0) + 1;
        this._dir.get_child('state').load_contents_async(null, (file, res) => {
            if (read !== this._stateReads)
                return;
            let state = 'idle';
            try {
                state = new TextDecoder().decode(file.load_contents_finish(res)[1]).trim();
            } catch {
                // A missing state file means the daemon is not running.
            }
            if (this._actor && state !== this._state)
                this._setState(state);
        });
    }

    _setState(state) {
        const previous = this._state;
        this._state = state;
        if (state === 'recording' || state === 'streaming')
            this._enterRecording();
        else if (state === 'transcribing')
            this._enterTranscribing();
        else if (previous === 'recording' || previous === 'streaming' || previous === 'transcribing')
            this._enterDone();
    }

    _enterRecording() {
        this._clearHoldTimer();
        // A new recording can start while the last result is still showing.
        this._actor.remove_style_pseudo_class('success');
        this._levels.fill(0);
        this._connect();
        this._stop.reactive = true;
        this._grabEscape();
        this._crossfade(this._recRow, this._statusRow);
        this._show();
    }

    _enterTranscribing() {
        this._disconnect();
        this._stop.reactive = false;
        this._grabEscape();
        this._setStatus({text: 'Transcribing', shimmer: true});
        this._crossfade(this._statusRow, this._recRow);
        this._show();
    }

    _enterDone() {
        this._releaseEscape();
        this._disconnect();
        this._stop.reactive = false;
        this._dir.get_child('outcome.json').load_contents_async(null, (file, res) => {
            let outcome = null;
            try {
                const parsed = JSON.parse(new TextDecoder().decode(file.load_contents_finish(res)[1]));
                if (Date.now() - parsed.at_ms < OUTCOME_MAX_AGE_MS)
                    outcome = parsed.outcome;
            } catch {
                // No outcome to show.
            }
            if (!this._actor || this._state !== 'idle')
                return; // A new recording started meanwhile.
            if (outcome === 'ok')
                this._showResult({text: DONE_TEXT, badge: 'success', icon: 'object-select-symbolic', holdMs: 1500});
            else if (OUTCOMES[outcome])
                this._showResult(OUTCOMES[outcome]);
            else
                this._hide(); // Cancelled, an accidental tap, or no fresh outcome.
        });
    }

    // Escape cancels the dictation without output, so the clipboard keeps its
    // contents. It is grabbed only while recording or transcribing, so apps
    // receive Escape normally the rest of the time.
    _grabEscape() {
        if (this._escAction)
            return;
        const action = global.display.grab_accelerator('Escape', Meta.KeyBindingFlags.NONE);
        if (action === Meta.KeyBindingAction.NONE) {
            console.warn('simplvoice bubble: could not grab Escape');
            return;
        }
        this._escAction = action;
        this._escName = Meta.external_binding_name_for_action(action);
        Main.wm.allowKeybinding(this._escName, Shell.ActionMode.NORMAL | Shell.ActionMode.OVERVIEW);
        this._escSignal = global.display.connect('accelerator-activated', (_d, activated) => {
            if (activated !== this._escAction)
                return;
            this._releaseEscape();
            this._run(['cancel']);
        });
    }

    _releaseEscape() {
        if (!this._escAction)
            return;
        global.display.disconnect(this._escSignal);
        global.display.ungrab_accelerator(this._escAction);
        Main.wm.allowKeybinding(this._escName, Shell.ActionMode.NONE);
        this._escAction = 0;
        this._escSignal = 0;
    }

    _showResult({text, badge, icon, holdMs}) {
        this._setStatus({text, shimmer: false, badge, icon});
        this._crossfade(this._statusRow, this._recRow);
        this._badge.set_scale(0.4, 0.4);
        this._badge.ease({scale_x: 1, scale_y: 1, duration: 320, mode: Clutter.AnimationMode.EASE_OUT_BACK});
        if (badge === 'success')
            this._actor.add_style_pseudo_class('success');
        this._clearHoldTimer();
        this._holdTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, holdMs, () => {
            this._holdTimer = 0;
            this._hide();
            return GLib.SOURCE_REMOVE;
        });
    }

    _setStatus({text, shimmer, badge = null, icon = null}) {
        this._text = {value: text, shimmer};
        this._badge.visible = badge !== null;
        for (const style of ['success', 'muted', 'error'])
            this._badge.remove_style_class_name(style);
        if (badge) {
            this._badge.add_style_class_name(badge);
            this._badgeIcon.icon_name = icon;
        }
        this._actor.remove_style_pseudo_class('success');
        // Size the label to its text, so the badge and text centre together.
        const layout = this._label.create_pango_layout(text);
        layout.set_font_description(this._label.get_theme_node().get_font());
        const [width] = layout.get_pixel_size();
        this._label.width = width + 2;
        this._label.queue_repaint();
    }

    // Showing and hiding.

    _crossfade(incoming, outgoing) {
        incoming.ease({opacity: 255, duration: FADE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        outgoing.ease({opacity: 0, duration: FADE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _show() {
        this._startAnimation();
        if (this._actor.visible && !this._hiding)
            return;
        this._hiding = false;
        this._actor.remove_all_transitions();
        this._actor.show();
        const monitor = Main.layoutManager.currentMonitor ?? Main.layoutManager.primaryMonitor;
        const area = Main.layoutManager.getWorkAreaForMonitor(monitor.index);
        const [, width] = this._actor.get_preferred_width(-1);
        const [, height] = this._actor.get_preferred_height(width);
        this._actor.set_position(
            Math.round(area.x + (area.width - width) / 2),
            Math.round(area.y + area.height - height - BOTTOM_GAP));
        this._actor.translation_y = 12;
        this._actor.ease({opacity: 255, translation_y: 0, duration: FADE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _hide() {
        this._hiding = true;
        this._actor.ease({
            opacity: 0,
            translation_y: 12,
            duration: 220,
            mode: Clutter.AnimationMode.EASE_IN_QUAD,
            onComplete: () => {
                if (!this._actor || !this._hiding)
                    return;
                this._hiding = false;
                this._actor.hide();
                this._actor.remove_style_pseudo_class('success');
                this._stopAnimation();
            },
        });
    }

    _startAnimation() {
        if (this._tick)
            return;
        let ticks = 0;
        this._tick = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 33, () => {
            this._meter.queue_repaint();
            if (this._text.shimmer)
                this._label.queue_repaint();
            // Backstop for a missed file event: while the bubble claims a
            // dictation is running, check the state file about once a second.
            if (++ticks % 30 === 0 && this._state !== 'idle')
                this._readState();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopAnimation() {
        if (this._tick)
            GLib.source_remove(this._tick);
        this._tick = 0;
    }

    _clearHoldTimer() {
        if (this._holdTimer)
            GLib.source_remove(this._holdTimer);
        this._holdTimer = 0;
    }

    _clearTimers() {
        this._stopAnimation();
        this._clearHoldTimer();
    }

    // Level socket.

    _connect() {
        if (this._cancellable)
            return;
        const cancellable = new Gio.Cancellable();
        this._cancellable = cancellable;
        this._leftover = new Uint8Array(0);
        const path = this._dir.get_child('audio.sock').get_path();
        new Gio.SocketClient().connect_async(Gio.UnixSocketAddress.new(path), cancellable, (client, res) => {
            try {
                this._conn = client.connect_finish(res);
            } catch (e) {
                if (!cancellable.is_cancelled())
                    console.warn(`simplvoice bubble: level socket unavailable: ${e.message}`);
                return;
            }
            this._read(this._conn.get_input_stream(), cancellable);
        });
    }

    _read(stream, cancellable) {
        stream.read_bytes_async(4096, GLib.PRIORITY_DEFAULT, cancellable, (s, res) => {
            let bytes;
            try {
                bytes = s.read_bytes_finish(res);
            } catch {
                return; // Cancelled or the daemon went away.
            }
            if (cancellable.is_cancelled())
                return;
            if (bytes.get_size() === 0) {
                // The daemon dropped us; reconnect while still recording.
                this._disconnect();
                GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
                    if (this._actor && this._state === 'recording')
                        this._connect();
                    return GLib.SOURCE_REMOVE;
                });
                return;
            }
            this._consume(bytes.toArray());
            this._read(s, cancellable);
        });
    }

    _consume(chunk) {
        const data = new Uint8Array(this._leftover.length + chunk.length);
        data.set(this._leftover);
        data.set(chunk, this._leftover.length);
        const whole = data.length - (data.length % FRAME_BYTES);
        const view = new DataView(data.buffer, data.byteOffset, whole);
        for (let offset = 0; offset < whole; offset += FRAME_BYTES) {
            const peakDb = view.getFloat32(offset + 12, true);
            const level = Number.isFinite(peakDb) ? (peakDb - FLOOR_DB) / -FLOOR_DB : 0;
            this._pending.push(Math.min(1, Math.max(0, level)));
            if (this._pending.length >= FRAMES_PER_BAR) {
                this._levels.shift();
                this._levels.push(Math.max(...this._pending));
                this._pending = [];
            }
        }
        this._leftover = data.slice(whole);
    }

    _disconnect() {
        this._cancellable?.cancel();
        this._cancellable = null;
        this._conn?.close(null);
        this._conn = null;
        this._pending = [];
    }

    // Painting.

    _paintMeter(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        const step = width / BARS;
        const barWidth = Math.max(2, step * 0.55);
        cr.setLineCap(Cairo.LineCap.ROUND);
        cr.setLineWidth(barWidth);
        for (let i = 0; i < BARS; i++) {
            const level = this._levels[i];
            const extent = Math.max(barWidth, level * (height - barWidth)) / 2;
            const x = step * (i + 0.5);
            cr.setSourceRGBA(1, 1, 1, 0.35 + 0.65 * Math.min(1, level * 1.6));
            cr.moveTo(x, height / 2 - extent + barWidth / 2);
            cr.lineTo(x, height / 2 + extent - barWidth / 2);
            cr.stroke();
        }
        cr.$dispose();
    }

    _paintText(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        const layout = PangoCairo.create_layout(cr);
        layout.set_font_description(area.get_theme_node().get_font());
        layout.set_text(this._text.value, -1);
        const [textWidth, textHeight] = layout.get_pixel_size();
        const x = (width - textWidth) / 2;
        if (this._text.shimmer) {
            // A soft highlight sweeps across dim text.
            const t = (GLib.get_monotonic_time() / 1e6 % SHIMMER_SECS) / SHIMMER_SECS;
            const band = Math.max(24, textWidth * 0.4);
            const centre = x - band + t * (textWidth + 2 * band);
            const gradient = new Cairo.LinearGradient(centre - band, 0, centre + band, 0);
            gradient.addColorStopRGBA(0, 1, 1, 1, 0.42);
            gradient.addColorStopRGBA(0.5, 1, 1, 1, 0.95);
            gradient.addColorStopRGBA(1, 1, 1, 1, 0.42);
            cr.setSource(gradient);
        } else {
            cr.setSourceRGBA(1, 1, 1, 0.95);
        }
        cr.moveTo(x, (height - textHeight) / 2);
        PangoCairo.show_layout(cr, layout);
        cr.$dispose();
    }

    _run(args) {
        // GNOME Shell's PATH may lack ~/.local/bin, where simplvoice installs.
        const exe = GLib.find_program_in_path('simplvoice') ??
            GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'simplvoice']);
        try {
            Gio.Subprocess.new([exe, ...args], Gio.SubprocessFlags.NONE);
        } catch (e) {
            console.warn(`simplvoice bubble: simplvoice ${args.join(' ')} failed: ${e.message}`);
        }
    }
}
