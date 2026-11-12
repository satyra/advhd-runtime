package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.Window;
import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.Map;

/** Real injected mouse and keyboard events verify both the picture and hit tests. */
final class MouseCursorScenario {
    static void run(Instrumentation test) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        Map<String, ?> before = new HashMap<>(settings.getAll());
        Bundle result = new Bundle();
        Activity activity = null;
        try {
            for (boolean enabled : new boolean[] {false, true}) {
                require(settings.edit().putBoolean("mouse_auto_move", enabled).putBoolean("skip_confirm_0", false).commit(), "Cannot set test preference");
                activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                test.waitForIdleSync(); Thread.sleep(600);
                final Activity current = activity;
                View title = (View) field(MainActivity.class, "titleMenu").get(current);
                int[] origin = new int[2]; title.getLocationOnScreen(origin);
                float scale = Math.min(title.getWidth() / 1280f, title.getHeight() / 720f);
                float rawX = origin[0] + title.getWidth() / 2f + (1030 - 640) * scale;
                float rawY = origin[1] + title.getHeight() / 2f + (680 - 360) * scale;
                float gapX = origin[0] + title.getWidth() / 2f + (150 - 640) * scale;
                float gapY = origin[1] + title.getHeight() / 2f + (600 - 360) * scale;
                mouse(test,gapX,gapY,MotionEvent.ACTION_HOVER_MOVE);
                mouse(test,gapX,gapY,MotionEvent.ACTION_DOWN);
                mouse(test,gapX+20,gapY+10,MotionEvent.ACTION_MOVE);
                mouse(test,gapX+20,gapY+10,MotionEvent.ACTION_UP);
                require(near(current,gapX+20,gapY+10),"Mouse drag and pointer position diverged");
                long now = SystemClock.uptimeMillis();
                for(int action:new int[]{MotionEvent.ACTION_DOWN,MotionEvent.ACTION_UP}) {
                    MotionEvent finger=MotionEvent.obtain(now,now,action,gapX,gapY,0);
                    finger.setSource(InputDevice.SOURCE_TOUCHSCREEN);test.sendPointerSync(finger);finger.recycle();
                }
                Object cursor=field(MainActivity.class,"virtualMouse").get(current);
                require(!field(cursor.getClass(),"active").getBoolean(cursor),"Touch input did not release the virtual mouse");
                mouse(test, rawX, rawY, MotionEvent.ACTION_HOVER_MOVE);
                require(near(current,rawX,rawY),"Mouse reactivation retained an old touch offset");
                click(test, rawX, rawY);
                Window confirmation = awaitDialog(current);
                Thread.sleep(350);
                if (enabled) {
                    require(atView(current, confirmation.getDecorView().findViewById(android.R.id.button1)), "Pointer did not reach affirmative button");
                    test.sendKeyDownUpSync(KeyEvent.KEYCODE_DPAD_LEFT); Thread.sleep(160);
                    require(atView(current, confirmation.getDecorView().findViewById(android.R.id.button2)), "Keyboard focus and pointer diverged");
                    click(test, rawX, rawY); Thread.sleep(160);
                    require(!current.isFinishing(), "Translated Cancel click activated affirmative action");
                    require(near(current, rawX, rawY), "Pointer did not return to pre-dialog position");
                    click(test, rawX, rawY); confirmation = awaitDialog(current); Thread.sleep(350);
                    require(atView(current, confirmation.getDecorView().findViewById(android.R.id.button1)), "Second confirmation pointer target differs");
                    try (java.io.FileOutputStream image = new java.io.FileOutputStream(test.getTargetContext().getExternalFilesDir(null) + "/mouse-confirmation.png")) {
                        test.getUiAutomation().takeScreenshot().compress(android.graphics.Bitmap.CompressFormat.PNG, 100, image);
                    }
                    click(test, rawX, rawY);
                    await(current::isDestroyed, 10000);
                } else {
                    require(near(current, rawX, rawY), "Disabled automatic pointer moved");
                    test.sendKeyDownUpSync(KeyEvent.KEYCODE_DPAD_LEFT); Thread.sleep(160);
                    require(near(current, rawX, rawY), "Disabled pointer followed keyboard focus");
                    test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK); Thread.sleep(160);
                    require(!current.isFinishing(), "Cancel exited the activity");
                    test.runOnMainSync(current::finish); await(current::isDestroyed, 10000);
                }
                activity = null;
            }
            result.putString("stream", "Mouse auto OFF kept the physical position; ON moved to YES, followed keyboard LEFT to Cancel, clicked Cancel using transformed coordinates, returned to the original position, then clicked YES and exited using the same physical coordinates.\n");
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n"); result.putString("error", error.toString());
        } finally {
            if (activity != null) { final Activity closing = activity; test.runOnMainSync(closing::finish); awaitUnchecked(closing::isDestroyed, 10000); }
            test.waitForIdleSync(); AutoSaveMarkerScenario.restore(settings, before);
            require(settings.getAll().equals(before), "Player preferences were not restored");
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
    private static void mouse(Instrumentation test, float x, float y, int action) {
        long now = SystemClock.uptimeMillis();
        MotionEvent.PointerProperties pointer = new MotionEvent.PointerProperties(); pointer.id = 0; pointer.toolType = MotionEvent.TOOL_TYPE_MOUSE;
        MotionEvent.PointerCoords coordinates = new MotionEvent.PointerCoords(); coordinates.x = x; coordinates.y = y; coordinates.pressure = action == MotionEvent.ACTION_DOWN ? 1 : 0; coordinates.size = 1;
        MotionEvent event = MotionEvent.obtain(now, now, action, 1, new MotionEvent.PointerProperties[] {pointer},
                new MotionEvent.PointerCoords[] {coordinates}, 0, (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE) ? MotionEvent.BUTTON_PRIMARY : 0,
                1, 1, 0, 0, InputDevice.SOURCE_MOUSE, 0);
        test.sendPointerSync(event); event.recycle();
    }
    private static void click(Instrumentation test, float x, float y) {
        mouse(test, x, y, MotionEvent.ACTION_DOWN); mouse(test, x, y, MotionEvent.ACTION_UP); test.waitForIdleSync();
    }
    private static Window awaitDialog(Activity activity) throws Exception {
        final Window[] result = new Window[1];
        await(() -> {
            Object cursor = field(MainActivity.class, "virtualMouse").get(activity);
            Map<?, ?> surfaces = (Map<?, ?>) field(cursor.getClass(), "surfaces").get(cursor);
            for (Object candidate : surfaces.keySet()) {
                Window window = (Window) candidate;
                if (window.getDecorView().findViewById(android.R.id.button1) != null) { result[0] = window; return true; }
            }
            return false;
        }, 10000);
        return result[0];
    }
    private static boolean atView(Activity activity, View view) throws Exception {
        int[] origin = new int[2]; view.getLocationOnScreen(origin);
        return near(activity, origin[0] + view.getWidth() / 2f, origin[1] + view.getHeight() / 2f);
    }
    private static boolean near(Activity activity, float x, float y) throws Exception {
        Object cursor = field(MainActivity.class, "virtualMouse").get(activity);
        return Math.abs(field(cursor.getClass(), "x").getFloat(cursor) - x) < 1 && Math.abs(field(cursor.getClass(), "y").getFloat(cursor) - y) < 1;
    }
    private static Field field(Class<?> type, String name) throws ReflectiveOperationException { Field field = type.getDeclaredField(name); field.setAccessible(true); return field; }
    private interface Check { boolean get() throws Exception; }
    private static void await(Check condition, long timeout) throws Exception {
        long end = SystemClock.uptimeMillis() + timeout;
        while (SystemClock.uptimeMillis() < end) { if (condition.get()) return; Thread.sleep(50); }
        throw new AssertionError("Timed out waiting for virtual mouse UI");
    }
    private static void awaitUnchecked(Check condition, long timeout) { try { await(condition, timeout); } catch (Exception error) { throw new RuntimeException(error); } }
    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
}
