package io.github.resistance2recomp;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.hardware.input.InputManager;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.HapticFeedbackConstants;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;

/**
 * On-screen controls for Resistance 2, drawn over the Vulkan surface.
 * State goes to project/res_touch.cpp, which exposes it as an SDL virtual
 * game controller (so cellPad sees an ordinary pad on the first free port).
 *
 * Layout rules (tablet, landscape):
 *  - Left thumb: fixed Mover ring bottom-left, L1 Zoom / L2 Correr just above
 *    it, compact D-pad and the rare buttons out of the thumb arc.
 *  - Right thumb: floating Mirar (a ghost ring appears where the thumb lands,
 *    with a dead zone, so turning never starts from a stray touch), a big
 *    Atirar on the right edge and the other actions in a second column.
 *  - Nothing is drawn over the game's ammo/grenade HUD (bottom-center-right)
 *    or the pause/score readouts.
 *  - Yields port 0 and hides when a physical controller connects.
 */
public class TouchPad extends View implements InputManager.InputDeviceListener {
    static native int nativeAttach();
    static native void nativeDetach();
    static native void nativeState(int buttons, int lx, int ly, int rx, int ry, int l2, int r2);

    // SDL_GameControllerButton bits.
    static final int A = 0, B = 1, X = 2, Y = 3, BACK = 4, START = 6,
            L3 = 7, R3 = 8, L1 = 9, R1 = 10, UP = 11, DOWN = 12, LEFT = 13, RIGHT = 14;
    // Pseudo buttons for analog triggers.
    static final int L2 = 30, R2 = 31;

    static final class Btn {
        final int bit; final String glyph, label; final int color; final boolean pill;
        float cx, cy, r, hw, hh;
        Btn(int bit, String glyph, String label, int color, boolean pill) {
            this.bit = bit; this.glyph = glyph; this.label = label;
            this.color = color; this.pill = pill;
        }
        boolean hit(float x, float y, float slop) {
            if (pill) return Math.abs(x - cx) <= hw * slop && Math.abs(y - cy) <= hh * slop;
            float dx = x - cx, dy = y - cy;
            return dx * dx + dy * dy <= (r * slop) * (r * slop);
        }
    }

    /** Fixed-anchor movement stick: deflection is measured from the ring centre. */
    static final class MoveStick {
        float homeX, homeY, cx, cy, kx, ky, radius;
        int pointer = -1, ax, ay;
        void reset() { pointer = -1; ax = ay = 0; cx = kx = homeX; cy = ky = homeY; }
        void anchor(int pid) { pointer = pid; cx = homeX; cy = homeY; }
        void move(float x, float y) {
            float dx = x - cx, dy = y - cy;
            float d = (float) Math.sqrt(dx * dx + dy * dy);
            float cd = Math.min(d, radius);
            if (d > 0.001f) {
                kx = cx + (dx / d) * cd;
                ky = cy + (dy / d) * cd;
            } else {
                kx = cx; ky = cy;
            }
            ax = ay = 0;
            float m = cd / radius;
            final float dead = 0.18f, full = 0.80f;
            if (m < dead) return;
            float k = Math.min(1f, (m - dead) / (full - dead));
            ax = Math.round((dx / d) * k * 32767f);
            ay = Math.round((dy / d) * k * 32767f);
        }
    }

    /** Floating look stick: appears where the thumb lands, ignores jitter. */
    static final class LookStick {
        float anchorX, anchorY, cx, cy, kx, ky, radius;
        int pointer = -1, ax, ay;
        void reset() { pointer = -1; ax = ay = 0; }
        void anchor(int pid, float x, float y) {
            pointer = pid; anchorX = cx = kx = x; anchorY = cy = ky = y; ax = ay = 0;
        }
        void move(float x, float y) {
            float dx = x - cx, dy = y - cy;
            float d = (float) Math.sqrt(dx * dx + dy * dy);
            float cd = Math.min(d, radius);
            if (d > 0.001f) {
                kx = cx + (dx / d) * cd;
                ky = cy + (dy / d) * cd;
            } else {
                kx = cx; ky = cy;
            }
            ax = ay = 0;
            float m = cd / radius;
            final float dead = 0.18f, full = 0.92f;
            if (m < dead) return;
            float k = Math.min(1f, (m - dead) / (full - dead));
            ax = Math.round((dx / d) * k * 32767f);
            ay = Math.round((dy / d) * k * 32767f);
        }
    }

    // Resistance 2 defaults: R1 fire, R2 alt fire, L1 zoom, L2 sprint,
    // X jump, O grenade, Square reload, Triangle weapon, R3 melee.
    private final Btn[] btns = {
        new Btn(A, "✕", "Pular", Color.rgb(125, 175, 255), false),
        new Btn(B, "○", "Granada", Color.rgb(255, 115, 115), false),
        new Btn(X, "□", "Recar.", Color.rgb(235, 140, 225), false),
        new Btn(Y, "△", "Arma", Color.rgb(95, 225, 175), false),
        new Btn(R1, "R1", "Atirar", Color.rgb(255, 150, 70), false),
        new Btn(R2, "R2", "Alt", Color.rgb(255, 215, 95), false),
        new Btn(R3, "R3", "Golpe", Color.rgb(225, 225, 225), false),
        new Btn(L1, "L1", "Zoom", Color.rgb(235, 235, 235), false),
        new Btn(L2, "L2", "Correr", Color.rgb(235, 235, 235), false),
        new Btn(UP, "▲", "", Color.WHITE, false),
        new Btn(DOWN, "▼", "", Color.WHITE, false),
        new Btn(LEFT, "◀", "", Color.WHITE, false),
        new Btn(RIGHT, "▶", "", Color.WHITE, false),
        new Btn(BACK, "SELECT", "", Color.WHITE, true),
        new Btn(START, "START", "", Color.WHITE, true),
    };
    private final Btn eye = new Btn(-1, "◉", "", Color.WHITE, true);
    private final MoveStick moveStick = new MoveStick();
    private final LookStick lookStick = new LookStick();

    private float padX, padY, padR, padArm;
    private int padPointer = -1, padBits;
    private static final int PAD_MASK = (1 << UP) | (1 << DOWN) | (1 << LEFT) | (1 << RIGHT);
    private final int[] owner = new int[32];
    private int pressed;
    private boolean hidden, physical, attached;
    private int sentButtons = -1, sentLx, sentLy, sentRx, sentRy, sentL2, sentR2;

    // Delayed release: keep buttons pressed for at least 250ms so the game registers them.
    // Both times are SystemClock.uptimeMillis(), the Handler's own clock: the
    // release runs at exactly releaseAt and a press in between cancels it.
    private static final int MIN_HOLD_MS = 250;
    private final long[] releaseAt = new long[32];
    private final long[] pressedAt = new long[32];

    // Sprint toggle: press L2 once to start sprinting, press again to stop.
    private boolean sprintToggled = false;

    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF pillRect = new RectF();
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final SharedPreferences prefs;

    public TouchPad(Context c) {
        super(c);
        prefs = c.getSharedPreferences("touchpad", Context.MODE_PRIVATE);
        hidden = prefs.getBoolean("hidden", false);
        stroke.setStyle(Paint.Style.STROKE);
        text.setTextAlign(Paint.Align.CENTER);
        java.util.Arrays.fill(owner, -1);
        InputManager im = (InputManager) c.getSystemService(Context.INPUT_SERVICE);
        if (im != null) im.registerInputDeviceListener(this, ui);
        physical = hasPhysicalController();
        ui.post(attachLoop);
    }

    private final Runnable attachLoop = new Runnable() {
        @Override public void run() {
            if (physical) { if (attached) { nativeDetach(); attached = false; } return; }
            if (!attached) attached = nativeAttach() != 0;
            if (!attached) ui.postDelayed(this, 500);
            else { sentButtons = -1; send(); }
        }
    };

    private static boolean hasPhysicalController() {
        for (int id : InputDevice.getDeviceIds()) {
            InputDevice d = InputDevice.getDevice(id);
            if (d == null || d.isVirtual()) continue;
            int s = d.getSources();
            if ((s & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
                    || (s & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK) return true;
        }
        return false;
    }

    private void devicesChanged() {
        boolean p = hasPhysicalController();
        if (p == physical) return;
        physical = p;
        releaseAll();
        ui.removeCallbacks(attachLoop);
        ui.post(attachLoop);
        invalidate();
    }

    @Override public void onInputDeviceAdded(int id) { devicesChanged(); }
    @Override public void onInputDeviceRemoved(int id) { devicesChanged(); }
    @Override public void onInputDeviceChanged(int id) { devicesChanged(); }

    @Override
    protected void onSizeChanged(int w, int h, int ow, int oh) {
        float u = Math.min(w, h) / 100f;   // 1u = 1% of the short side

        // Top bar: SELECT / hide / START, kept inside the game image.
        float topY = 7.4f * u;
        placePill(BACK,  w / 2f - 13.5f * u, topY, 5.0f * u, 2.4f * u);
        placePill(START, w / 2f + 13.5f * u, topY, 5.0f * u, 2.4f * u);
        eye.cx = w / 2f; eye.cy = topY; eye.hw = 3.2f * u; eye.hh = 2.4f * u;

        // Left column: L1/L2 sit well above the Mover ring.
        place(L1, 9.0f * u, h - 50.0f * u, 5.2f * u);
        place(L2, 22.0f * u, h - 50.0f * u, 5.2f * u);

        float dx = 13.0f * u, dy = 30.0f * u, dg = 5.0f * u, dr = 3.3f * u;
        place(UP,    dx,      dy - dg, dr);
        place(DOWN,  dx,      dy + dg, dr);
        place(LEFT,  dx - dg, dy,      dr);
        place(RIGHT, dx + dg, dy,      dr);
        padX = dx; padY = dy; padArm = dg; padR = dg + dr * 1.15f;

        moveStick.radius = 14.0f * u;
        moveStick.homeX = 14.0f * u;
        moveStick.homeY = h - 14.0f * u;
        moveStick.reset();

        // Right column 1 (outer edge, thumb rest): Atirar, Alt, Granada.
        place(R1, w - 9.5f * u, h - 25.0f * u, 7.8f * u);   // Atirar (big)
        place(R2, w - 12.5f * u, h - 42.0f * u, 5.6f * u);  // Alt fire
        place(B,  w - 12.0f * u, h - 58.0f * u, 5.2f * u);  // Granada

        // Right column 2 (inner, above the ammo HUD): Pular, Recarregar.
        place(A,  w - 28.0f * u, h - 26.0f * u, 6.0f * u);  // Pular
        place(X,  w - 30.0f * u, h - 38.0f * u, 5.4f * u);  // Recarregar

        // Rare buttons: top-right corner, clear of both thumbs' resting spot.
        place(Y,  w - 26.0f * u, 12.0f * u, 4.8f * u);      // Arma
        place(R3, w - 11.0f * u, 12.0f * u, 4.8f * u);      // Golpe

        lookStick.radius = 11.0f * u;
        lookStick.reset();

        text.setTextSize(3.4f * u);
        stroke.setStrokeWidth(0.34f * u);
        invalidate();
    }

    private void place(int bit, float x, float y, float r) {
        for (Btn b : btns) if (b.bit == bit) { b.cx = x; b.cy = y; b.r = r; }
    }

    private void placePill(int bit, float x, float y, float hw, float hh) {
        for (Btn b : btns) if (b.bit == bit) { b.cx = x; b.cy = y; b.hw = hw; b.hh = hh; }
    }

    @Override
    protected void onDraw(Canvas c) {
        if (physical) return;
        drawButton(c, eye, hidden ? 0x40 : 0x6A, false);
        if (hidden) return;
        drawMoveStick(c);
        drawLookStick(c);
        fill.setColor(Color.argb(0x1E, 0, 0, 0));
        c.drawCircle(padX, padY, padR, fill);
        stroke.setColor(Color.argb(0x40, 255, 255, 255));
        c.drawCircle(padX, padY, padR, stroke);
        for (Btn b : btns) drawButton(c, b, 0x54, isDown(b.bit));
        // Sprint indicator (top-left, near move stick)
        if (sprintToggled) {
            fill.setColor(Color.argb(0xE0, 0, 255, 0));
            text.setColor(Color.argb(0xFF, 0, 255, 0));
            text.setTextSize(text.getTextSize() * 0.7f);
            c.drawText("SPRINT", moveStick.homeX, moveStick.homeY - moveStick.radius - text.getTextSize() * 1.5f, text);
            text.setTextSize(text.getTextSize() / 0.7f);
        }
    }

    private void drawButton(Canvas c, Btn b, int alpha, boolean down) {
        fill.setColor(down ? Color.argb(0x92, 255, 255, 255) : Color.argb(alpha / 2, 0, 0, 0));
        stroke.setColor(Color.argb(alpha + 0x50, Color.red(b.color), Color.green(b.color), Color.blue(b.color)));
        if (b.pill) {
            pillRect.set(b.cx - b.hw, b.cy - b.hh, b.cx + b.hw, b.cy + b.hh);
            c.drawRoundRect(pillRect, b.hh, b.hh, fill);
            c.drawRoundRect(pillRect, b.hh, b.hh, stroke);
        } else {
            c.drawCircle(b.cx, b.cy, b.r, fill);
            c.drawCircle(b.cx, b.cy, b.r, stroke);
        }
        float size = text.getTextSize();
        if (b.pill) {
            text.setTextSize(b.hh * 0.95f);
        } else {
            text.setTextSize(b.glyph.length() > 2 ? size * 0.62f : b.r * 0.84f);
        }
        text.setColor(Color.argb(alpha + 0x70, Color.red(b.color), Color.green(b.color), Color.blue(b.color)));
        c.drawText(b.glyph, b.cx, b.cy + text.getTextSize() * 0.35f, text);
        if (!b.label.isEmpty() && !b.pill) {
            text.setTextSize(size * 0.46f);
            text.setColor(Color.argb(alpha + 0x4A, 255, 255, 255));
            c.drawText(b.label, b.cx, b.cy + b.r + size * 0.52f, text);
        }
        text.setTextSize(size);
    }

    private void drawMoveStick(Canvas c) {
        boolean on = moveStick.pointer >= 0;
        fill.setColor(Color.argb(0x24, 0, 0, 0));
        c.drawCircle(moveStick.cx, moveStick.cy, moveStick.radius, fill);
        stroke.setColor(Color.argb(on ? 0xB0 : 0x60, 255, 255, 255));
        c.drawCircle(moveStick.cx, moveStick.cy, moveStick.radius, stroke);
        fill.setColor(Color.argb(on ? 0xB4 : 0x50, 255, 255, 255));
        c.drawCircle(moveStick.kx, moveStick.ky, moveStick.radius * 0.36f, fill);
    }

    private void drawLookStick(Canvas c) {
        if (lookStick.pointer < 0) return;   // ghost: only while the thumb is down
        fill.setColor(Color.argb(0x1C, 0, 0, 0));
        c.drawCircle(lookStick.cx, lookStick.cy, lookStick.radius, fill);
        stroke.setColor(Color.argb(0x88, 255, 255, 255));
        c.drawCircle(lookStick.cx, lookStick.cy, lookStick.radius, stroke);
        stroke.setColor(Color.argb(0x50, 255, 255, 255));
        c.drawCircle(lookStick.cx, lookStick.cy, lookStick.radius * 0.11f, stroke);
        fill.setColor(Color.argb(0xA0, 255, 255, 255));
        c.drawCircle(lookStick.kx, lookStick.ky, lookStick.radius * 0.30f, fill);
    }


    private boolean isDown(int bit) { return (pressed & (1 << bit)) != 0; }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (physical) return false;
        int action = e.getActionMasked();
        int idx = e.getActionIndex();
        int pid = e.getPointerId(idx);
        switch (action) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                down(pid, e.getX(idx), e.getY(idx));
                break;
            case MotionEvent.ACTION_MOVE:
                for (int i = 0; i < e.getPointerCount(); i++) moved(e.getPointerId(i), e.getX(i), e.getY(i));
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                up(pid);
                break;
            case MotionEvent.ACTION_CANCEL:
                releaseAll();
                break;
        }
        send();
        invalidate();
        return true;
    }

    private void down(int pid, float x, float y) {
        if (eye.hit(x, y, 1.4f)) {
            hidden = !hidden;
            prefs.edit().putBoolean("hidden", hidden).apply();
            if (hidden) releaseAll();
            performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
            return;
        }
        if (hidden) return;
        if (padPointer < 0 && inPad(x, y)) {
            padPointer = pid;
            padMove(x, y);
            return;
        }
        for (Btn b : btns)
            if (((1 << b.bit) & PAD_MASK) == 0 && b.hit(x, y, 1.18f)) {
                press(b.bit, pid);
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
                return;
            }
        final boolean leftZone = x < getWidth() * 0.45f && y > getHeight() * 0.35f;
        if (moveStick.pointer < 0 && leftZone) {
            moveStick.anchor(pid);
            moveStick.move(x, y);
        } else if (lookStick.pointer < 0 && x >= getWidth() * 0.70f && y < getHeight() * 0.70f) {
            // Look stick ONLY in far-right upper area (thumb rest position for camera)
            // This prevents accidental activation when moving thumb slides right
            lookStick.anchor(pid, x, y);
        }
    }

    private void moved(int pid, float x, float y) {
        if (pid == moveStick.pointer) { moveStick.move(x, y); return; }
        if (pid == lookStick.pointer) { lookStick.move(x, y); return; }
        if (pid == padPointer) { padMove(x, y); return; }
        int held = -1;
        for (int bit = 0; bit < 32; bit++) if (owner[bit] == pid) held = bit;
        if (held < 0 || held == R1 || held == R2 || held == R3 || held == L1 || held == L2
                || held == BACK || held == START) return;
        for (Btn b : btns)
            if (b.bit != held && !b.pill && b.bit != R1 && b.bit != R2 && b.bit != R3
                    && ((1 << b.bit) & PAD_MASK) == 0 && b.hit(x, y, 1.0f)) {
                releaseImmediate(held); // slide = immediate
                press(b.bit, pid);
                return;
            }
    }

    private void up(int pid) {
        if (pid == moveStick.pointer) moveStick.reset();
        if (pid == lookStick.pointer) lookStick.reset();
        if (pid == padPointer) { padPointer = -1; padSet(0); }
        for (int bit = 0; bit < 32; bit++) if (owner[bit] == pid) release(bit);
    }

    private boolean inPad(float x, float y) {
        float dx = x - padX, dy = y - padY;
        return dx * dx + dy * dy <= padR * padR;
    }

    private void padMove(float x, float y) {
        float dx = x - padX, dy = y - padY;
        int bits = 0;
        if (dx * dx + dy * dy > padArm * padArm * 0.0625f) {
            final float t = 2.414f;
            float ax = Math.abs(dx), ay = Math.abs(dy);
            if (dx > 0 && ay < t * ax) bits |= 1 << RIGHT;
            if (dx < 0 && ay < t * ax) bits |= 1 << LEFT;
            if (dy > 0 && ax < t * ay) bits |= 1 << DOWN;
            if (dy < 0 && ax < t * ay) bits |= 1 << UP;
        }
        padSet(bits);
    }

    private void padSet(int bits) {
        if (bits == padBits) return;
        if (bits != 0) performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
        padBits = bits;
        pressed = (pressed & ~PAD_MASK) | bits;
    }

    // Buttons that need minimum hold time (action buttons that the game misses on short taps)
    private static boolean needsHold(int bit) {
        return bit == A || bit == B || bit == X || bit == Y || bit == R1 || bit == R2 || bit == R3 || bit == L1;
        // L2 is sprint toggle - tap to toggle, not hold
    }

    private void press(int bit, int pid) {
        if (bit == L2) {
            // L2 is sprint toggle - tap to toggle, don't hold
            toggleSprint();
            return;
        }
        owner[bit] = pid;
        pressed |= 1 << bit;
        releaseAt[bit] = 0; // cancel any pending delayed release
        pressedAt[bit] = SystemClock.uptimeMillis();
    }

    // The finger is gone: a short tap stays pressed until MIN_HOLD_MS after
    // the press. The old version compared the Handler's uptime delay against
    // the wall clock: a check that ran 1 ms early left the button pressed for
    // good, and a new press inside the 250 ms was released by the old timer.
    private void release(int bit) {
        owner[bit] = -1;
        final long due = pressedAt[bit] + MIN_HOLD_MS;
        if (!needsHold(bit) || SystemClock.uptimeMillis() >= due) {
            releaseImmediate(bit);
            return;
        }
        releaseAt[bit] = due;
        ui.postAtTime(() -> {
            if (releaseAt[bit] != due) return; // pressed again, or released already
            releaseImmediate(bit);
            send();
            invalidate();
        }, due);
    }

    private void releaseImmediate(int bit) {
        owner[bit] = -1;
        pressed &= ~(1 << bit);
        releaseAt[bit] = 0;
    }

    private void releaseAll() {
        java.util.Arrays.fill(owner, -1);
        java.util.Arrays.fill(releaseAt, 0);
        pressed = 0;
        sprintToggled = false;
        padPointer = -1; padBits = 0;
        moveStick.reset();
        lookStick.reset();
        send();
    }

    private void send() {
        if (!attached) return;
        int buttons = pressed & 0x7FFF;
        // Sprint toggle: hold the L2 analog trigger (SDL_CONTROLLER_AXIS_TRIGGERLEFT)
        // while toggled. L2 is a trigger axis, not a button, so it must go out
        // through l2Trigger; the old bit-30 button was never sent to SDL.
        int l2Trigger = (isDown(L2) || sprintToggled) ? 32767 : 0;
        int r2 = isDown(R2) ? 32767 : 0;
        
        int moveX = moveStick.ax;
        int moveY = moveStick.ay;
        int rx = lookStick.ax, ry = lookStick.ay;
        
        if (buttons == sentButtons && moveX == sentLx && moveY == sentLy
                && rx == sentRx && ry == sentRy && l2Trigger == sentL2 && r2 == sentR2) return;
        sentButtons = buttons; sentLx = moveX; sentLy = moveY;
        sentRx = rx; sentRy = ry; sentL2 = l2Trigger; sentR2 = r2;
        nativeState(buttons, moveX, moveY, rx, ry, l2Trigger, r2);
    }

    // Toggle sprint when L2 button is pressed (not held)
    private void toggleSprint() {
        sprintToggled = !sprintToggled;
        performHapticFeedback(sprintToggled ? HapticFeedbackConstants.LONG_PRESS : HapticFeedbackConstants.KEYBOARD_TAP);
        send();
        invalidate();
    }
}
