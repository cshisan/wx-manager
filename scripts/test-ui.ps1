param(
    [string]$Executable = (Join-Path $PSScriptRoot '../target/release/wx-manager.exe'),
    [switch]$TitlebarOnly,
    [switch]$PolishOnly,
    [switch]$RefinementOnly,
    [switch]$MenusOnly,
    [switch]$SettingsOnly,
    [switch]$PreferencesOnly
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Drawing
if (-not ('WxManagerUiTest' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class WxManagerUiTest {
    public static double InkCenter(Bitmap bitmap, int left, int top, int width, int height, int inset) {
        var background = bitmap.GetPixel(left + inset, top + inset);
        var first = int.MaxValue;
        var last = -1;
        for (var y = top + inset; y < top + height - inset; y++) {
            for (var x = left + inset; x < left + width - inset; x++) {
                var pixel = bitmap.GetPixel(x, y);
                // Native caption glyphs dim when the embedded target owns the foreground.
                if (Math.Max(Math.Abs(pixel.R - background.R), Math.Max(Math.Abs(pixel.G - background.G), Math.Abs(pixel.B - background.B))) <= 40) continue;
                first = Math.Min(first, y);
                last = Math.Max(last, y);
            }
        }
        if (last < 0) throw new InvalidOperationException("No visible glyph in the controlled caption region.");
        return (first + last) / 2.0;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    struct GuiInfo {
        public uint Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public Rect CaretRect;
    }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetSystemMetricsForDpi(int index, uint dpi);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern bool IsChild(IntPtr parent, IntPtr child);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SetWindowTextW")] static extern bool SetWindowText(IntPtr hwnd, string text);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int command);
    [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr hwnd, int id);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr GetPropW(IntPtr hwnd, string name);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string className, string windowName);
    [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr hwnd, IntPtr menu, uint item, out Rect rect);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr menu, uint item, System.Text.StringBuilder text, int count, uint flags);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
    [DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint message, IntPtr wp, IntPtr lp, uint flags, uint timeout, out IntPtr result);
    public static bool OwnedWindow(IntPtr hwnd, int expectedPid) {
        uint pid;
        return GetWindowThreadProcessId(hwnd, out pid) != 0 && pid == (uint)expectedPid;
    }
    public static bool ClickTrayExit(IntPtr root, int pid) {
        var popup = FindWindowW("#32768", null);
        if (popup == IntPtr.Zero || !OwnedWindow(popup, pid)) return false;
        IntPtr menu;
        if (SendMessageTimeoutW(popup, 0x1e1, IntPtr.Zero, IntPtr.Zero, 3, 1000, out menu) == IntPtr.Zero)
            throw new InvalidOperationException("Could not read the controlled tray menu.");
        var label = new System.Text.StringBuilder(64);
        Rect rect;
        if (GetMenuStringW(menu, 2, label, label.Capacity, 0) == 0 || label.ToString() != "退出应用" ||
            !GetMenuItemRect(root, menu, 2, out rect)) throw new InvalidOperationException("Unexpected controlled tray menu action.");
        ClickManagerAt(root, pid, (rect.Left+rect.Right)/2, (rect.Top+rect.Bottom)/2);
        return true;
    }
    public static bool SetTitle(IntPtr hwnd, string text) { return SetWindowText(hwnd, text); }
    public static bool OwnedPoint(int x, int y, int expectedPid) {
        return OwnedWindow(WindowFromPoint(new Point { X = x, Y = y }), expectedPid);
    }
    public static bool PointerReleased() { return (GetAsyncKeyState(1) & 0x8000) == 0; }
    public static bool IsHosted(IntPtr root, IntPtr target) {
        var carrier = GetParent(target);
        return carrier != IntPtr.Zero && GetParent(carrier) == root && IsChild(carrier, target);
    }
    public static bool IsManagerForeground(IntPtr root) {
        var foreground = GetForegroundWindow();
        uint pid;
        return foreground == root || (GetWindowThreadProcessId(root, out pid) != 0 &&
            GetParent(foreground) == root && OwnedWindow(foreground, (int)pid));
    }
    public static bool HasIcon(IntPtr hwnd) {
        IntPtr icon;
        return SendMessageTimeoutW(hwnd, 0x7f, new IntPtr(1), IntPtr.Zero, 3, 1000, out icon) != IntPtr.Zero && icon != IntPtr.Zero;
    }
    public static IntPtr FocusWindow(IntPtr hwnd) {
        uint pid;
        var thread = GetWindowThreadProcessId(hwnd, out pid);
        var info = new GuiInfo { Size = (uint)Marshal.SizeOf(typeof(GuiInfo)) };
        return thread != 0 && GetGUIThreadInfo(thread, ref info) ? info.Focus : IntPtr.Zero;
    }
    public static void VerifyEdit(IntPtr hwnd, string value) {
        var buffer = Marshal.StringToHGlobalUni(value);
        try {
            IntPtr result;
            if (SendMessageTimeoutW(hwnd, 0xc, IntPtr.Zero, buffer, 3, 1000, out result) == IntPtr.Zero || result == IntPtr.Zero)
                throw new InvalidOperationException("Controlled WM_SETTEXT failed.");
            if (SendMessageTimeoutW(hwnd, 0xd, new IntPtr(value.Length + 1), buffer, 3, 1000, out result) == IntPtr.Zero ||
                result.ToInt64() != value.Length || Marshal.PtrToStringUni(buffer, value.Length) != value)
                throw new InvalidOperationException("Controlled Unicode edit did not round-trip.");
        } finally { Marshal.FreeHGlobal(buffer); }
    }
    public static Rect Bounds(IntPtr hwnd) {
        Rect rect;
        if (!GetWindowRect(hwnd, out rect)) throw new InvalidOperationException("GetWindowRect failed.");
        return rect;
    }
    public static Rect ClientBounds(IntPtr hwnd) {
        Rect rect;
        var origin = new Point();
        if (!GetClientRect(hwnd, out rect) || !ClientToScreen(hwnd, ref origin))
            throw new InvalidOperationException("Could not locate the client area.");
        return new Rect { Left = origin.X, Top = origin.Y, Right = origin.X + rect.Right, Bottom = origin.Y + rect.Bottom };
    }
    public static bool ReceivesPointer(IntPtr hwnd) {
        var rect = Bounds(hwnd);
        var hit = WindowFromPoint(new Point { X = (rect.Left + rect.Right) / 2, Y = (rect.Top + rect.Bottom) / 2 });
        return hit == hwnd || IsChild(hwnd, hit);
    }
    public static bool ContentFits(IntPtr root, IntPtr target) {
        Rect client;
        var origin = new Point();
        if (!GetClientRect(root, out client) || !ClientToScreen(root, ref origin))
            throw new InvalidOperationException("Could not locate the native content area.");
        var scale = GetDpiForWindow(root) / 96.0;
        var targetRect = Bounds(target);
        var viewport = Bounds(GetParent(target));
        var edge = (int)Math.Round(10 * scale);
        return targetRect.Left == viewport.Left - edge &&
            targetRect.Top == viewport.Top - (int)Math.Round(32 * scale) &&
            targetRect.Right == viewport.Right + edge && targetRect.Bottom == viewport.Bottom + edge &&
            (Math.Abs(viewport.Left - origin.X - Math.Round(240 * scale)) <= 1 ||
                Math.Abs(viewport.Left - origin.X - Math.Round(64 * scale)) <= 1) &&
            Math.Abs(viewport.Top - origin.Y - Math.Round(48 * scale)) <= 1 &&
            viewport.Right == origin.X + client.Right && viewport.Bottom == origin.Y + client.Bottom;
    }
    public static void VerifyTitlebarCrop(IntPtr root, int managerPid, IntPtr target, int targetPid) {
        if (!OwnedWindow(root, managerPid) || !OwnedWindow(target, targetPid) || !IsHosted(root, target))
            throw new InvalidOperationException("Crop check left the controlled windows.");
        var carrier = GetParent(target);
        if (!OwnedWindow(carrier, managerPid)) throw new InvalidOperationException("Carrier identity changed.");
        var viewport = Bounds(carrier);
        var bounds = Bounds(target);
        var cropped = (int)Math.Round(32 * GetDpiForWindow(root) / 96.0);
        var edge = (int)Math.Round(10 * GetDpiForWindow(root) / 96.0);
        if (viewport.Right <= viewport.Left || viewport.Bottom <= viewport.Top ||
            bounds.Left != viewport.Left - edge || bounds.Top + cropped != viewport.Top ||
            bounds.Right != viewport.Right + edge || bounds.Bottom != viewport.Bottom + edge)
            throw new InvalidOperationException("Title crop left a gap or did not follow the viewport.");
        for (var id = 2; id <= 5; id++) {
            var button = GetDlgItem(target, id);
            if (!OwnedWindow(button, targetPid)) throw new InvalidOperationException("Title button identity changed.");
            var rect = Bounds(button);
            var hit = WindowFromPoint(new Point { X = (rect.Left + rect.Right) / 2, Y = (rect.Top + rect.Bottom) / 2 });
            if (rect.Bottom > viewport.Top || hit == target || IsChild(target, hit))
                throw new InvalidOperationException("A cropped title button is still visible or receives pointer input.");
        }
    }
    public static IntPtr OpenPopup(IntPtr target, int expectedPid) {
        IntPtr popup;
        if (!OwnedWindow(target, expectedPid) ||
            SendMessageTimeoutW(target, 0x8001, IntPtr.Zero, IntPtr.Zero, 3, 1000, out popup) == IntPtr.Zero ||
            popup == IntPtr.Zero || !OwnedWindow(popup, expectedPid))
            throw new InvalidOperationException("Controlled probe did not create its own popup.");
        return popup;
    }
    public static void ClickProbeButton(IntPtr root, int managerPid, IntPtr target, int targetPid) {
        ClickProbeButton(root, managerPid, target, targetPid, 1);
    }
    public static bool ProbeButtonReady(IntPtr target, int targetPid, int id) {
        var button = GetDlgItem(target, id);
        if (!OwnedWindow(target, targetPid) || !OwnedWindow(button, targetPid)) return false;
        var rect = Bounds(button);
        return rect.Right > rect.Left && rect.Bottom > rect.Top &&
            WindowFromPoint(new Point { X = (rect.Left + rect.Right) / 2, Y = (rect.Top + rect.Bottom) / 2 }) == button;
    }
    public static void ClickManagerAt(IntPtr root, int managerPid, int x, int y) {
        ClickManagerAt(root, managerPid, x, y, 1);
    }
    public static void ClickManagerAt(IntPtr root, int managerPid, int x, int y, int clicks) {
        var point = new Point { X = x, Y = y };
        var bounds = Bounds(root);
        if (!OwnedWindow(root, managerPid) || !IsManagerForeground(root) ||
            x < bounds.Left || x >= bounds.Right || y < bounds.Top || y >= bounds.Bottom ||
            !OwnedWindow(WindowFromPoint(point), managerPid) || (GetAsyncKeyState(1) & 0x8000) != 0)
            throw new InvalidOperationException("Click would leave the controlled manager.");
        Point original;
        if (!GetCursorPos(out original)) throw new InvalidOperationException("Could not save pointer position.");
        var pressed = false;
        try {
            if (!SetCursorPos(x - 2, y)) throw new InvalidOperationException("Could not position pointer on the controlled row.");
            // Deliver pointer movement so TitleBar refreshes its interactive input regions.
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(100);
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(100);
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("Could not settle the controlled pointer.");
            System.Threading.Thread.Sleep(100);
            if (!IsManagerForeground(root) || !OwnedWindow(WindowFromPoint(point), managerPid))
                throw new InvalidOperationException("Controlled manager lost the pointer before clicking.");
            for (var click = 0; click < clicks; click++) {
                if (!IsManagerForeground(root) || !OwnedWindow(WindowFromPoint(point), managerPid))
                    throw new InvalidOperationException("Controlled manager lost the pointer during repeated clicks.");
                mouse_event(2, 0, 0, 0, UIntPtr.Zero);
                pressed = true;
                System.Threading.Thread.Sleep(80);
                mouse_event(4, 0, 0, 0, UIntPtr.Zero);
                pressed = false;
                if (clicks > 1) {
                    System.Threading.Thread.Sleep(80);
                    if (IsZoomed(root)) throw new InvalidOperationException("Repeated toolbar clicks maximized the controlled manager.");
                }
            }
            // Let XAML process the release before restoring the pointer outside the app.
            System.Threading.Thread.Sleep(150);
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer position.");
        }
    }
    public static void DragTitlebar(IntPtr root, int managerPid, int x, int y) {
        var point = new Point { X = x, Y = y };
        if (!OwnedWindow(root, managerPid) || !IsManagerForeground(root) ||
            !OwnedWindow(WindowFromPoint(point), managerPid) || (GetAsyncKeyState(1) & 0x8000) != 0)
            throw new InvalidOperationException("Titlebar drag would leave the controlled manager.");
        Point original;
        if (!GetCursorPos(out original)) throw new InvalidOperationException("Could not save pointer position.");
        var before = Bounds(root);
        var pressed = false;
        try {
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("Could not position pointer on titlebar.");
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(100);
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(100);
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("Could not settle pointer on titlebar.");
            System.Threading.Thread.Sleep(100);
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            pressed = true;
            System.Threading.Thread.Sleep(100);
            // Cross the native drag threshold in steps, allowing its move loop to start.
            for (var step = 1; step <= 8; step++) {
                if (!SetCursorPos(x + step * 4, y + step * 2)) throw new InvalidOperationException("Could not drag the controlled titlebar.");
                System.Threading.Thread.Sleep(50);
            }
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            pressed = false;
            System.Threading.Thread.Sleep(100);
            var after = Bounds(root);
            // The native move loop can consume the system drag threshold before moving the window.
            var dpi = GetDpiForWindow(root);
            if (Math.Abs(after.Left-before.Left-32) > GetSystemMetricsForDpi(68,dpi) ||
                Math.Abs(after.Top-before.Top-16) > GetSystemMetricsForDpi(69,dpi) ||
                after.Right-after.Left != before.Right-before.Left || after.Bottom-after.Top != before.Bottom-before.Top)
                throw new InvalidOperationException(String.Format("Unified titlebar moved ({0}, {1}) instead of (32, 16), from ({2}, {3}) at ({4}, {5}).", after.Left-before.Left, after.Top-before.Top, before.Left, before.Top, x, y));
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetWindowPos(root, IntPtr.Zero, before.Left, before.Top, 0, 0, 0x15))
                throw new InvalidOperationException("Could not restore the controlled manager position.");
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer after titlebar drag.");
        }
    }
    public static void PressKey(IntPtr root, int managerPid, byte key, bool control) {
        if (!OwnedWindow(root, managerPid) || !IsManagerForeground(root) ||
            (GetAsyncKeyState(key) & 0x8000) != 0 || (GetAsyncKeyState(0x11) & 0x8000) != 0)
            throw new InvalidOperationException("Keyboard check would leave the controlled manager or overlap pressed keys.");
        try {
            if (control) keybd_event(0x11, 0, 0, UIntPtr.Zero);
            keybd_event(key, 0, 0, UIntPtr.Zero);
        } finally {
            keybd_event(key, 0, 2, UIntPtr.Zero);
            if (control) keybd_event(0x11, 0, 2, UIntPtr.Zero);
        }
    }
    public static void ClickProbeButton(IntPtr root, int managerPid, IntPtr target, int targetPid, int id) {
        if ((GetAsyncKeyState(1) & 0x8000) != 0) throw new InvalidOperationException("Release the mouse button before testing native clicks.");
        var button = GetDlgItem(target, id);
        var rect = Bounds(button);
        var point = new Point { X = (rect.Left + rect.Right) / 2, Y = (rect.Top + rect.Bottom) / 2 };
        if ((!IsManagerForeground(root) && GetForegroundWindow() != target) || !OwnedWindow(root, managerPid) ||
            !OwnedWindow(target, targetPid) || !OwnedWindow(button, targetPid) || WindowFromPoint(point) != button)
            throw new InvalidOperationException("Native button is occluded or outside the controlled processes.");
        Point original;
        if (!GetCursorPos(out original)) throw new InvalidOperationException("Could not save pointer position.");
        var pressed = false;
        var clicks = id == 1 ? GetWindowLongPtr(target, -21).ToInt64() : GetPropW(target, "WxManager.TitleActions").ToInt64();
        try {
            if (!SetCursorPos(point.X, point.Y)) throw new InvalidOperationException("Could not position pointer on controlled button.");
            System.Threading.Thread.Sleep(100);
            if ((!IsManagerForeground(root) && GetForegroundWindow() != target) || WindowFromPoint(point) != button)
                throw new InvalidOperationException("Native button lost the pointer before clicking.");
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            pressed = true;
            System.Threading.Thread.Sleep(400);
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            pressed = false;
            for (var attempt = 0; attempt < 100; attempt++) {
                var delivered = id == 1 ? GetWindowLongPtr(target, -21).ToInt64() : GetPropW(target, "WxManager.TitleActions").ToInt64();
                if (delivered > clicks) return;
                System.Threading.Thread.Sleep(10);
            }
            uint pid;
            var info = new GuiInfo { Size = (uint)Marshal.SizeOf(typeof(GuiInfo)) };
            GetGUIThreadInfo(GetWindowThreadProcessId(target, out pid), ref info);
            throw new InvalidOperationException("Controlled click was not delivered: id=" + id + ", target=" + target + ", focus=" + info.Focus + ", capture=" + info.Capture + ", button=" + button + ", foreground=" + GetForegroundWindow());
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer position.");
        }
    }
    public static void DragCroppedContent(IntPtr root, int managerPid, IntPtr target, int targetPid) {
        VerifyTitlebarCrop(root, managerPid, target, targetPid);
        var viewport = Bounds(GetParent(target));
        var start = new Point { X = viewport.Right - 120, Y = viewport.Top + 8 };
        var end = new Point { X = start.X + 60, Y = start.Y };
        if (!IsManagerForeground(root) || (GetAsyncKeyState(1) & 0x8000) != 0 ||
            WindowFromPoint(start) != target || WindowFromPoint(end) != target)
            throw new InvalidOperationException("Content drag would leave the controlled blank area: foreground=" + GetForegroundWindow() +
                ", root=" + root + ", carrier=" + GetParent(target) + ", pressed=" + GetAsyncKeyState(1) +
                ", startHit=" + WindowFromPoint(start) + ", endHit=" + WindowFromPoint(end) + ", target=" + target);
        Point original;
        if (!GetCursorPos(out original)) throw new InvalidOperationException("Could not save pointer position.");
        var before = Bounds(target);
        var pressed = false;
        try {
            if (!SetCursorPos(start.X, start.Y)) throw new InvalidOperationException("Could not position pointer for controlled drag.");
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            pressed = true;
            System.Threading.Thread.Sleep(100);
            if (!SetCursorPos(end.X, end.Y)) throw new InvalidOperationException("Could not move pointer inside controlled content.");
            System.Threading.Thread.Sleep(400);
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            pressed = false;
            System.Threading.Thread.Sleep(100);
            var after = Bounds(target);
            if (GetPropW(target, "WxManager.TitleMoves") != IntPtr.Zero ||
                before.Left != after.Left || before.Top != after.Top || before.Right != after.Right || before.Bottom != after.Bottom)
                throw new InvalidOperationException("Dragging exposed content moved the cropped window.");
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer after content drag.");
        }
    }
    public static void VerifyEmbeddedGestures(IntPtr root, int managerPid, IntPtr target, int targetPid) {
        if (!OwnedWindow(root, managerPid) || !OwnedWindow(target, targetPid) || !IsHosted(root, target))
            throw new InvalidOperationException("Gesture test requires the controlled embedded probe.");
        var viewport = Bounds(GetParent(target));
        var scale = GetDpiForWindow(root) / 96.0;
        var points = new[] {
            new Point { X = viewport.Left + (int)(24*scale), Y = viewport.Top + (int)(400*scale) },
            new Point { X = viewport.Left + (int)(8*scale), Y = viewport.Top + (int)(400*scale) },
            new Point { X = viewport.Left + (int)(2*scale), Y = viewport.Top + (int)(400*scale) },
            new Point { X = viewport.Right - (int)(2*scale), Y = viewport.Top + (int)(100*scale) },
            new Point { X = (viewport.Left+viewport.Right)/2, Y = viewport.Bottom - (int)(2*scale) }
        };
        Point original;
        if (!GetCursorPos(out original) || (GetAsyncKeyState(1) & 0x8000) != 0)
            throw new InvalidOperationException("Pointer is unavailable for controlled gesture testing.");
        var before = Bounds(target);
        var pressed = false;
        try {
            foreach (var point in points) {
                // Carrier clipping/focus settles asynchronously after dismissing a XAML notice.
                for (var retry=0; retry<50 && WindowFromPoint(point) != target; retry++) System.Threading.Thread.Sleep(20);
                if (WindowFromPoint(point) != target) throw new InvalidOperationException("Gesture point is outside the controlled target: point=" + point.X + "," + point.Y + ", hit=" + WindowFromPoint(point) + ", target=" + target);
                var moves = GetPropW(target, "WxManager.TitleMoves");
                var resizes = GetPropW(target, "WxManager.EdgeResizes");
                if (!SetCursorPos(point.X, point.Y)) throw new InvalidOperationException("Could not position gesture pointer.");
                System.Threading.Thread.Sleep(80);
                mouse_event(2, 0, 0, 0, UIntPtr.Zero); pressed = true;
                System.Threading.Thread.Sleep(80);
                for (var step=1; step<=4; step++) {
                    if (!SetCursorPos(point.X+step*4, point.Y-step*4)) throw new InvalidOperationException("Could not drag probe edge.");
                    System.Threading.Thread.Sleep(30);
                }
                mouse_event(4, 0, 0, 0, UIntPtr.Zero); pressed = false;
                System.Threading.Thread.Sleep(80);
                var after = Bounds(target);
                if (GetPropW(target, "WxManager.TitleMoves") != moves || GetPropW(target, "WxManager.EdgeResizes") != resizes ||
                    GetPropW(target, "WxManager.GeometryEscaped") != IntPtr.Zero ||
                    before.Left != after.Left || before.Top != after.Top || before.Right != after.Right || before.Bottom != after.Bottom)
                    throw new InvalidOperationException("Embedded custom move/resize gesture reached the target.");
            }
            if (GetPropW(target, "WxManager.ClientMoves") == IntPtr.Zero)
                throw new InvalidOperationException("Client-side drag was not exercised.");
            IntPtr changed;
            if (SendMessageTimeoutW(target, 0x8002, IntPtr.Zero, IntPtr.Zero, 3, 1000, out changed) == IntPtr.Zero || changed != IntPtr.Zero)
                throw new InvalidOperationException("Target geometry changed before the initiating call returned.");
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore gesture pointer.");
        }
    }
    public static void DragToProbe(IntPtr root, int managerPid, int startX, int startY, IntPtr target, int targetPid, bool cancel) {
        if ((GetAsyncKeyState(1) & 0x8000) != 0 || (GetAsyncKeyState(0x1b) & 0x8000) != 0)
            throw new InvalidOperationException("Release the mouse button and Escape before running the pointer regression.");
        Point original;
        if (!GetCursorPos(out original)) throw new InvalidOperationException("Could not save the pointer position.");
        var pressed = false;
        try {
            var end = Bounds(target);
            var endPoint = new Point { X = (end.Left + end.Right) / 2, Y = (end.Top + end.Bottom) / 2 };
            if (!IsManagerForeground(root) || !OwnedWindow(root, managerPid) || !OwnedWindow(target, targetPid) ||
                !OwnedWindow(WindowFromPoint(new Point { X = startX, Y = startY }), managerPid) ||
                !OwnedWindow(WindowFromPoint(endPoint), targetPid))
                throw new InvalidOperationException("Pointer test would leave the controlled windows.");
            if (!SetCursorPos(startX, startY)) throw new InvalidOperationException("Could not position the pointer on the controlled crosshair.");
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            pressed = true;
            var captured = false;
            for (var attempt = 0; attempt < 100; attempt++) {
                uint pid;
                var info = new GuiInfo { Size = (uint)Marshal.SizeOf(typeof(GuiInfo)) };
                if (GetGUIThreadInfo(GetWindowThreadProcessId(root, out pid), ref info) && info.Capture == root) { captured = true; break; }
                System.Threading.Thread.Sleep(10);
            }
            if (!captured) throw new InvalidOperationException("Crosshair did not capture the actual pointer press.");
            if (cancel) {
                if (GetForegroundWindow() != root || !OwnedWindow(FocusWindow(root), managerPid))
                    throw new InvalidOperationException("Escape would leave the controlled manager.");
                keybd_event(0x1b, 0, 0, UIntPtr.Zero);
                keybd_event(0x1b, 0, 2, UIntPtr.Zero);
                for (var attempt = 0; attempt < 100; attempt++) {
                    uint pid;
                    var info = new GuiInfo { Size = (uint)Marshal.SizeOf(typeof(GuiInfo)) };
                    if (GetGUIThreadInfo(GetWindowThreadProcessId(root, out pid), ref info) && info.Capture != root) return;
                    System.Threading.Thread.Sleep(10);
                }
                throw new InvalidOperationException("Actual Escape did not cancel crosshair capture.");
            }
            if (!OwnedWindow(WindowFromPoint(endPoint), targetPid) || !SetCursorPos(endPoint.X, endPoint.Y))
                throw new InvalidOperationException("Controlled drop target became unavailable.");
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            pressed = false;
        } finally {
            if (pressed) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore the pointer position after the controlled drag.");
        }
    }
    public static void HoverCapture(IntPtr root, int managerPid, int x, int y, string path, int frames = 1) {
        var point = new Point { X = x, Y = y };
        Point original;
        if (!OwnedWindow(root, managerPid) || !IsManagerForeground(root) ||
            !OwnedWindow(WindowFromPoint(point), managerPid) || (GetAsyncKeyState(1) & 0x8000) != 0 ||
            !GetCursorPos(out original))
            throw new InvalidOperationException("Hover check would leave the controlled manager.");
        try {
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("Could not hover the controlled button.");
            // A nonzero move delivers hover to XAML; a second move crosses the TitleBar input sink.
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(frames == 1 ? 100 : 16);
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(frames == 1 ? 250 : 16);
            if (!IsManagerForeground(root) || !OwnedWindow(WindowFromPoint(point), managerPid))
                throw new InvalidOperationException("Controlled manager lost the pointer during hover.");
            for (var i = 0; i < frames; i++) {
                Capture(root, frames == 1 ? path : path + "-" + i.ToString("D2") + ".png");
                if (frames > 1) System.Threading.Thread.Sleep(50);
            }
        } finally {
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer after hover.");
        }
    }
    public static void HoverFrames(IntPtr root, int managerPid, int left, int top, int width, int height, string path, int count = 90, bool movingThumb = false) {
        Point original;
        var bounds = ClientBounds(root);
        var x = left + (count > 90 ? 4 : width / 2);
        var y = top + height / 2;
        if (!OwnedWindow(root, managerPid) || !IsManagerForeground(root) ||
            !OwnedPoint(x, y, managerPid) || (GetAsyncKeyState(1) & 0x8000) != 0 || !GetCursorPos(out original))
            throw new InvalidOperationException("Hover frames would leave the controlled manager at " + x + "," + y + ": root=" + root +
                ", foreground=" + GetForegroundWindow() + ", point=" + WindowFromPoint(new Point { X = x, Y = y }) +
                ", pressed=" + GetAsyncKeyState(1) + ", owned=" + OwnedWindow(root, managerPid) + ": " + path);
        var frames = new System.Collections.Generic.List<Bitmap>();
        var pointerPositions = new System.Collections.Generic.List<string>();
        Rect window;
        if (!GetWindowRect(root, out window)) throw new InvalidOperationException("Could not locate controlled window.");
        using (var surface = new Bitmap(window.Right - window.Left, window.Bottom - window.Top))
        using (var renderer = Graphics.FromImage(surface))
        try {
            if (!SetCursorPos(bounds.Left + 4, bounds.Top + 4)) throw new InvalidOperationException("Could not leave controlled button.");
            mouse_event(1, 1, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(250);
            for (var i = 0; i < count; i++) {
                if (i == 1) {
                    if (!SetCursorPos(x, y)) throw new InvalidOperationException("Could not enter controlled button.");
                    mouse_event(1, 1, 0, 0, UIntPtr.Zero);
                }
                if (i == 2) mouse_event(1, 1, 0, 0, UIntPtr.Zero);
                // Stay inside the same control and keep tooltips from obscuring its sampled pixels.
                if (i > 2 && !SetCursorPos(x + i % 2, y))
                    throw new InvalidOperationException("Could not move inside the controlled button.");
                var hdc = renderer.GetHdc();
                try {
                    if (!PrintWindow(root, hdc, 2)) throw new InvalidOperationException("Could not render controlled window.");
                } finally { renderer.ReleaseHdc(hdc); }
                frames.Add(surface.Clone(new Rectangle(left-window.Left, top-window.Top, width, height), PixelFormat.Format32bppArgb));
                Point actual;
                if (!GetCursorPos(out actual)) throw new InvalidOperationException("Could not verify controlled hover position.");
                pointerPositions.Add(i + ": " + actual.X + "," + actual.Y);
                if (i > 2 && (actual.X < left+2 || actual.X >= left+width-2 || actual.Y < top+2 || actual.Y >= top+height-2 ||
                    Math.Abs(actual.X-x) > 3 || Math.Abs(actual.Y-y) > 3 || !OwnedPoint(actual.X,actual.Y,managerPid) || !PointerReleased()))
                    throw new InvalidOperationException("Pointer input interrupted controlled hover: " + path +
                        ", actual=" + actual.X + "," + actual.Y + ", expected=" + x + "," + y +
                        ", owned=" + OwnedPoint(actual.X,actual.Y,managerPid) + ", released=" + PointerReleased());
                System.Threading.Thread.Sleep(16);
            }
            if (!IsManagerForeground(root) || !OwnedPoint(x, y, managerPid))
                throw new InvalidOperationException("Controlled button lost hover during capture.");
            for (var i = 0; i < frames.Count; i++) frames[i].Save(path + "-" + i.ToString("D2") + ".png", ImageFormat.Png);
            var normal = frames[0];
            var hover = frames[frames.Count - 1];
            var settled = false;
            for (var i = 1; i < frames.Count; i++) {
                var matches = true;
                for (var row = 0; row < height; row++) {
                    for (var col = 0; col < width; col++) {
                        var a = normal.GetPixel(col, row);
                        var b = hover.GetPixel(col, row);
                        var c = frames[i].GetPixel(col, row);
                        // Every pixel includes the border, glyph and label; allow minor rasterization rounding.
                        if ((!movingThumb && (c.R < Math.Min(a.R,b.R)-3 || c.R > Math.Max(a.R,b.R)+3 ||
                            c.G < Math.Min(a.G,b.G)-3 || c.G > Math.Max(a.G,b.G)+3 ||
                            c.B < Math.Min(a.B,b.B)-3 || c.B > Math.Max(a.B,b.B)+3)))
                            throw new InvalidOperationException("Hover flash at frame " + i + " pixel " + col + "," + row + ": " + path);
                        if (Math.Abs(c.R-b.R)>3 || Math.Abs(c.G-b.G)>3 || Math.Abs(c.B-b.B)>3) matches = false;
                    }
                }
                if (settled && !matches) throw new InvalidOperationException("Hover state returned after settling at frame " + i + ": " + path);
                settled |= matches;
            }
        } finally {
            System.IO.File.WriteAllLines(path + "-pointer.txt", pointerPositions);
            foreach (var bitmap in frames) bitmap.Dispose();
            if (!SetCursorPos(original.X, original.Y)) throw new InvalidOperationException("Could not restore pointer after hover frames.");
        }
    }
    public static void Capture(IntPtr hwnd, string path) {
        Rect rect;
        if (!GetWindowRect(hwnd, out rect)) throw new InvalidOperationException("GetWindowRect failed.");
        using (var bitmap = new Bitmap(rect.Right - rect.Left, rect.Bottom - rect.Top))
        using (var graphics = Graphics.FromImage(bitmap)) {
            var hdc = graphics.GetHdc();
            try {
                if (!PrintWindow(hwnd, hdc, 2)) throw new InvalidOperationException("PrintWindow failed.");
            } finally { graphics.ReleaseHdc(hdc); }
            bitmap.Save(path, ImageFormat.Png);
        }
    }
}
'@ -ReferencedAssemblies System.Drawing
}

$rootPath = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$runPath = Join-Path $rootPath ('artifacts/ui-' + [guid]::NewGuid().ToString('N'))
$profilePath = Join-Path $runPath 'profile'
$applicationPath = Join-Path $runPath 'application'
# A portable application writes beside its executable; stage our own copy before testing.
New-Item -ItemType Directory -Path $applicationPath -Force | Out-Null
foreach ($item in Get-ChildItem -LiteralPath (Split-Path -Parent $executablePath) -Force) {
    if ($item.Name.StartsWith('.')) { continue }
    if ($item.Name -eq 'bubbles.ico') { continue }
    if ($item.Name -like 'config*.toml' -or $item.Name -eq 'setting.ini' -or $item.Name -like 'wx-manager.log*') { continue }
    if ($item.PSIsContainer) {
        if ($item.Name -in @('build','deps','examples','incremental','docs')) { continue }
    } elseif ($item.Extension -in @('.d','.pdb','.rlib','.rmeta')) { continue }
    elseif ($item.Extension -eq '.exe' -and $item.FullName -ne $executablePath) { continue }
    Copy-Item -LiteralPath $item.FullName -Destination $applicationPath -Recurse -Force
}
$executablePath = Join-Path $applicationPath ([IO.Path]::GetFileName($executablePath))
$configPath = Join-Path $applicationPath 'config.toml'
New-Item -ItemType Directory -Path $profilePath -Force | Out-Null
New-Item -ItemType Directory -Path (Split-Path -Parent $configPath) -Force | Out-Null
$launchProbePath = Join-Path $runPath 'Weixin.exe'
$probeExecutablePath = Join-Path $runPath 'probe/Weixin.exe'
Push-Location $rootPath
try {
    & rustc --edition=2024 --crate-name wx_launch_probe -C debuginfo=0 (Join-Path $PSScriptRoot 'fixtures/launch_probe.rs') -o $launchProbePath
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the isolated Weixin launch fixture.' }
} finally { Pop-Location }
$legacyConfig = "launch_count = 2`ntheme = 'system'`ncontainers = ['窗口 1']`n"
[IO.File]::WriteAllText($configPath,$legacyConfig,[Text.UTF8Encoding]::new($false))
$script:process = $null
$script:window = $null
$checks = [System.Collections.Generic.List[string]]::new()
$probes = [System.Collections.Generic.List[object]]::new()

function Wait-Until([scriptblock]$Predicate, [string]$Message) {
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        try {
            $result = & $Predicate
            if ($result) { return $result }
        } catch [System.Windows.Automation.ElementNotAvailableException] {
            # Reactor can replace a control between discovery and reading its state.
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw $Message
}

function Find-Control([string]$Id) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id)
    return $script:window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Control([string]$Id) {
    return Wait-Until { Find-Control $Id } "Control not found: $Id"
}

function Invoke-Control([string]$Id) {
    $control = Control $Id
    if (-not $control.Current.IsEnabled) { throw "Cannot invoke disabled control: $Id" }
    $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 80
    if ($Id -eq 'nav.toggle') { Start-Sleep -Milliseconds 200 }
}

function Set-Input([string]$Id, [string]$Value) {
    $control = Control $Id
    if ($Id -in @('settings.count','launch.count')) {
        $condition = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
        $edit = $control.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
        if ($edit) { $control = $edit }
    }
    $control.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Value)
    if ($Id -eq 'settings.count') { (Control 'settings.theme.0').SetFocus() }
    Start-Sleep -Milliseconds 80
}

function Wait-Config([string]$Pattern) {
    $null = Wait-Until {
        (Test-Path -LiteralPath $configPath) -and
        ((Read-Config) -match $Pattern)
    } "Configuration did not match: $Pattern"
}

function Read-Config {
    # Observing a save must not deny the atomic replacement being tested.
    $stream = [System.IO.FileStream]::new($configPath, [System.IO.FileMode]::Open,
        [System.IO.FileAccess]::Read, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
    $reader = [System.IO.StreamReader]::new($stream, [System.Text.Encoding]::UTF8)
    try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
}

function Wait-Status([string]$Text) {
    $null = Wait-Until {
        foreach ($id in @('status','dialog.error')) {
            $notice = Find-Control $id
            if ($notice -and $notice.Current.Name.Contains($Text)) { return $true }
        }
    } "Missing status: $Text"
}

function Dismiss-Notice {
    $notice = Find-Control 'status'
    if ($notice) {
        $button = Find-Control 'notice.dismiss'
        if ($button) { $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
        $null = Wait-Until { $null -eq (Find-Control 'status') } 'Notice did not close.'
        Start-Sleep -Milliseconds 200
    }
}

function Assert-FloatingNotice {
    $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $null = Wait-Until {
        $notice = Find-Control 'status'
        if (-not $notice) { return $false }
        $rect = $notice.Current.BoundingRectangle
        [Math]::Abs(($rect.Left+$rect.Right-$client.Left-$client.Right)/2) -le $scale -and
            [Math]::Abs($rect.Top-$client.Top-64*$scale) -le $scale -and
            $rect.Left -ge $client.Left -and $rect.Right -le $client.Right -and $rect.Bottom -le $client.Bottom
    } 'Notification is not floating at the top center of the client area.'
    $rect = (Control 'status').Current.BoundingRectangle
    if (-not [WxManagerUiTest]::OwnedPoint([int](($rect.Left+$rect.Right)/2),[int]($rect.Bottom-8*$scale),$script:process.Id)) {
        throw 'Notification is covered by the embedded native window.'
    }
}

function Select-Theme([string]$Name) {
    Select-Combo 'settings.theme' $Name
}

function Select-Combo([string]$Id, [string]$Name) {
    if ($Id -in @('settings.theme','settings.accent')) {
        $names = if ($Id -eq 'settings.theme') { @('跟随系统','浅色','深色') } else { @('紫罗兰','蓝色','翡翠绿','玫瑰红') }
        $index = [Array]::IndexOf($names,$Name)
        if ($index -lt 0) { throw "Unknown option: $Id $Name" }
        Invoke-Control "$Id.$index"
        return
    }
    $combo = Control $Id
    $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    $nameCondition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    $ownedCondition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$script:process.Id)
    $item = Wait-Until {
        # A WinUI popup can be a separate UIA root; only inspect this test's process.
        $roots = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
            [System.Windows.Automation.TreeScope]::Children, $ownedCondition)
        foreach ($ownedRoot in $roots) {
            $found = $ownedRoot.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $nameCondition)
            if ($found) { return $found }
        }
    } "Combo item not found: $Name"
    $item.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
}

function Start-App {
    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $executablePath
    $info.WorkingDirectory = $runPath
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
    $info.EnvironmentVariables['LOCALAPPDATA'] = $profilePath
    $script:process = [System.Diagnostics.Process]::Start($info)
    $null = Wait-Until {
        $script:process.Refresh()
        if ($script:process.HasExited) { throw 'Application exited before creating its window.' }
        $script:process.MainWindowHandle -ne [IntPtr]::Zero
    } 'Application window did not appear.'
    $script:window = [System.Windows.Automation.AutomationElement]::FromHandle($script:process.MainWindowHandle)
    if ($script:window.Current.ProcessId -ne $script:process.Id) { throw 'Unexpected UIA process owner.' }
    # Repeated launches cascade off the desktop; keep pointer checks inside the primary screen.
    if (-not [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle,[IntPtr]::Zero,48,48,0,0,0x15)) { throw 'Could not position the controlled manager.' }
    (Control 'nav.toggle').SetFocus()
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Controlled manager did not enter foreground after launch.'
    $null = Control 'container.add'
    Assert-UnifiedToolbar
}

function Assert-NativeCaptions {
    foreach ($id in @('Minimize',$(if (Find-Control 'Restore') { 'Restore' } else { 'Maximize' }),'Close')) {
        $control = Control $id
        $parent = [System.Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($control)
        if ($control.Current.FrameworkId -eq 'XAML' -or $parent.Current.ClassName -ne 'ReunionWindowingCaptionControls') {
            throw "Caption button is not provided by Windows App Runtime: $id"
        }
    }
}

function Assert-NoticeLayout([string]$Kind) {
    $null = Wait-Until { (Control 'notice.icon').Current.Name -eq $Kind } "Wrong notification kind: $Kind"
    Assert-FloatingNotice
    # Compare geometry only after the slide completes; sequential UIA reads can span animation frames.
    Start-Sleep -Milliseconds 200
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $text = (Control 'notice.text').Current.BoundingRectangle
    foreach ($id in @('notice.icon','notice.dismiss')) {
        $rect = (Control $id).Current.BoundingRectangle
        if ([Math]::Abs(($rect.Top+$rect.Bottom-$text.Top-$text.Bottom)/2) -gt 1.5*$scale) { throw "Notification does not share its text block center: $id" }
    }
    if ($text.Left -lt (Control 'notice.icon').Current.BoundingRectangle.Right+7*$scale -or
        $text.Right -gt (Control 'notice.dismiss').Current.BoundingRectangle.Left-7*$scale) { throw 'Notification columns overlap or lose their spacing.' }
    if (Find-Control 'notice.action') {
        $action = (Control 'notice.action').Current.BoundingRectangle
        if ($action.Left -lt $text.Right+7*$scale -or [Math]::Abs(($action.Top+$action.Bottom-$text.Top-$text.Bottom)/2) -gt $scale) { throw 'Notification action is not inline with its text.' }
        if ((Control 'status').Current.BoundingRectangle.Height -gt 49*$scale) { throw 'Launch notice was stretched by its action.' }
    }
    $snapshot = Join-Path $runPath "notice-optical-$Kind.png"
    [WxManagerUiTest]::Capture($script:process.MainWindowHandle,$snapshot)
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $bitmap = [Drawing.Bitmap]::FromFile($snapshot)
    try {
        $card = (Control 'status').Current.BoundingRectangle
        $left = $card.Left-$bounds.Left
        $top = $card.Top-$bounds.Top
        $surface = $bitmap.GetPixel([int]($left+$card.Width/2),[int]($top+3*$scale)).ToArgb()
        $quarter = $bitmap.GetPixel([int]($left+$card.Width/4),[int]($top+3*$scale)).ToArgb()
        $corner = $bitmap.GetPixel([int]($left+3*$scale),[int]($top+3*$scale)).ToArgb()
        if ($quarter -ne $surface -or $corner -eq $surface) { throw "Notification does not have a capsule outline: $Kind" }
        if (Find-Control 'notice.action') {
            $action = (Control 'notice.action').Current.BoundingRectangle
            $fill = $bitmap.GetPixel([int](($action.Left+$action.Right)/2-$bounds.Left),[int]($action.Top-$bounds.Top+4*$scale)).ToArgb()
            if ($fill -ne $surface -or [Math]::Abs($action.Height-32*$scale) -gt $scale) {
                throw 'Notification action must remain an unfilled 32 DIP link.'
            }
            $label = (Control 'notice.action').FindFirst([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text)).Current.BoundingRectangle
            foreach ($fraction in @(0.05,0.5,0.95)) {
                $ink = $bitmap.GetPixel([int]($label.Left+$label.Width*$fraction-$bounds.Left),[int]($label.Bottom-$bounds.Top)).ToArgb() -band 0xffffff
                if ($ink -notin @(0x006775,0x71dce5)) { throw 'Notice action lost its separate link color or continuous underline.' }
            }
        }
        $centers = @{}
        foreach ($id in @('notice.text','notice.icon','notice.dismiss','notice.action')) {
            $control = Find-Control $id
            if (-not $control) { continue }
            if ($id -eq 'notice.action') {
                $control = $control.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text))
                if (-not $control) { throw 'Inline action text is missing.' }
            }
            $rect = $control.Current.BoundingRectangle
            # Keep the capsule's curved stroke outside the icon ink sample; retain the full 16 DIP glyph.
            $inset = if ($id -eq 'notice.dismiss') { [int](8*$scale) } elseif ($id -eq 'notice.icon') { [int](2*$scale) } else { 0 }
            $centers[$id] = [WxManagerUiTest]::InkCenter($bitmap,
                [int]($rect.Left-$bounds.Left),[int]($rect.Top-$bounds.Top),
                [int]$rect.Width,[int]$rect.Height,$inset)
        }
        foreach ($id in @('notice.icon','notice.dismiss')) {
            if ([Math]::Abs($centers[$id]-$centers['notice.text']) -gt 1.5*$scale) {
                throw "Notification ink is not visually centered: $Kind $id ($($centers[$id]) vs $($centers['notice.text']))"
            }
        }
        $capsuleCenter = ($card.Top+$card.Bottom)/2-$bounds.Top
        foreach ($id in $centers.Keys) {
            if ([Math]::Abs($centers[$id]+0.5-$capsuleCenter) -gt $scale) {
                throw "Notification ink is below or above the capsule center: $Kind $id ($($centers[$id]+0.5) vs $capsuleCenter)"
            }
        }
    } finally { $bitmap.Dispose() }
}

function Assert-FooterInk([string]$Snapshot) {
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $settings = (Control 'settings.open').Current.BoundingRectangle
    $launch = Control 'launch.default'
    $label = $launch.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text)).Current.BoundingRectangle
    $count = (Control 'launch.options').FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text)).Current.BoundingRectangle
    $center = ($settings.Top+$settings.Bottom)/2
    $regions = @(
        @('gear',(($settings.Left+$settings.Right)/2-10*$scale),(20*$scale)),
        @('play',($label.Left-26*$scale),(20*$scale)),
        @('launch text',$label.Left,$label.Width),
        @('count text',$count.Left,$count.Width)
    )
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot+'.png')))
    try {
        foreach ($region in $regions) {
            $top = [int][Math]::Round($center-$bounds.Top-12*$scale)
            $ink = [WxManagerUiTest]::InkCenter($bitmap,[int][Math]::Round($region[1]-$bounds.Left),$top,
                [int][Math]::Round($region[2]),[int][Math]::Round(24*$scale),0)+0.5
            if ([Math]::Abs($ink-($center-$bounds.Top)) -gt 0.5*$scale) {
                throw "Footer visible center is misaligned: $($region[0]) in $Snapshot ($ink vs $($center-$bounds.Top))"
            }
        }
    } finally { $bitmap.Dispose() }
}
function Assert-SettingsAlignment([string]$Snapshot) {
    $button = (Control 'settings.open').Current.BoundingRectangle
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot+'.png')))
    try {
        $center = [WxManagerUiTest]::InkCenter($bitmap,
            [int](($button.Left+$button.Right)/2-$bounds.Left-10*$scale),
            [int](($button.Top+$button.Bottom)/2-$bounds.Top-10*$scale),
            [int](20*$scale),[int](20*$scale),0)+0.5
        if ([Math]::Abs($center-(($button.Top+$button.Bottom)/2-$bounds.Top)) -gt $scale) { throw 'Settings gear is not visually centered.' }
    } finally { $bitmap.Dispose() }
}
function Assert-SettingsGroupsAndCount([string]$Snapshot) {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $form = (Control 'settings.form').Current.BoundingRectangle
    foreach ($name in @('外观','微信启动','窗口行为')) {
        $label = (Control "settings.group.$name").Current.BoundingRectangle
        if ([Math]::Abs($label.Left-$form.Left-16*$scale) -gt $scale -or $label.Bottom -ge (Control "settings.row.$name.0").Current.BoundingRectangle.Top) { throw "Group title must align above its card: $name" }
    }
    foreach ($id in @('外观.0','外观.1','窗口行为.0','微信启动.0','微信启动.1','微信启动.2')) {
        $row = (Control "settings.row.$id").Current.BoundingRectangle
        if ([Math]::Abs($row.Height-56*$scale) -gt $scale) { throw "Single-line settings rows must share a 56 DIP height: $id ($($row.Height))" }
    }
    $rect = (Control 'settings.count').Current.BoundingRectangle
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot+'.png')))
    try {
        $center = [WxManagerUiTest]::InkCenter($bitmap,[int]($rect.Left-$bounds.Left),
            [int]($rect.Top-$bounds.Top),[int](36*$scale),[int]$rect.Height,[int](8*$scale))+0.5
        if ([Math]::Abs($center-(($rect.Top+$rect.Bottom)/2-$bounds.Top)) -gt $scale) {
            throw 'Default launch count is not optically centered in its field row.'
        }
    } finally { $bitmap.Dispose() }
}

function Open-PopupWithMotionCheck([string]$Trigger, [string]$Snapshot) {
    (Control $Trigger).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $paths = @()
    for ($frame=0; $frame -lt 10; $frame++) {
        $path = Join-Path $runPath ("$Snapshot-{0:D2}.png" -f $frame)
        [WxManagerUiTest]::Capture($script:process.MainWindowHandle,$path)
        $paths += $path
        Start-Sleep -Milliseconds 12
    }
    $panel = (Control 'popup.panel').Current.BoundingRectangle
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $colors = foreach ($path in $paths) {
        $bitmap = [Drawing.Bitmap]::FromFile($path)
        try { $bitmap.GetPixel([int](($panel.Left+$panel.Right)/2-$bounds.Left),[int][Math]::Floor($panel.Top-$bounds.Top)) }
        finally { $bitmap.Dispose() }
    }
    $end = $colors[-1]
    $distances = @($colors | ForEach-Object { [Math]::Max([Math]::Abs($_.R-$end.R),[Math]::Max([Math]::Abs($_.G-$end.G),[Math]::Abs($_.B-$end.B))) })
    if ($distances[0] -lt 5 -or -not @($distances | Where-Object { $_ -gt 1 -and $_ -lt $distances[0]-1 }).Count) {
        throw "Popup did not produce intermediate fade frames: $Snapshot ($distances)"
    }
    for ($i=1; $i -lt $distances.Count; $i++) {
        if ($distances[$i] -gt $distances[$i-1]+3) { throw "Popup fade reversed or flashed: $Snapshot" }
    }
    $distances | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath "$Snapshot.json") -Encoding UTF8
}

function Assert-OverlayBorder([string]$Id, [double]$Radius) {
    $rect = (Control $Id).Current.BoundingRectangle
    $points = @(
        @(($rect.Left+0.5),(($rect.Top+$rect.Bottom)/2)),
        @(($rect.Right-0.5),(($rect.Top+$rect.Bottom)/2)),
        @((($rect.Left+$rect.Right)/2),($rect.Top+0.5)),
        @((($rect.Left+$rect.Right)/2),($rect.Bottom-0.5))
    )
    foreach ($sx in @(-1,1)) { foreach ($sy in @(-1,1)) {
        $cx = if ($sx -eq -1) { $rect.Left+$Radius } else { $rect.Right-$Radius }
        $cy = if ($sy -eq -1) { $rect.Top+$Radius } else { $rect.Bottom-$Radius }
        foreach ($angle in @(15,30,45,60,75)) {
            $theta = $angle*[Math]::PI/180
            $points += ,@(($cx+$sx*($Radius-0.5)*[Math]::Cos($theta)),($cy+$sy*($Radius-0.5)*[Math]::Sin($theta)))
        }
    } }
    foreach ($point in $points) {
        $x = [int][Math]::Floor($point[0]); $y = [int][Math]::Floor($point[1])
        if (-not [WxManagerUiTest]::OwnedPoint($x,$y,$script:process.Id)) {
            throw "Overlay border is covered by native content: $Id at $x,$y; bounds=$rect"
        }
    }
}

function Assert-ButtonCorners([string]$Snapshot, [string]$Id = 'launch.group', [double]$Radius = 20) {
    $rect = (Control $Id).Current.BoundingRectangle
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath "$Snapshot.png"))
    try {
        $background = $bitmap.GetPixel([int]($rect.Left-$bounds.Left-2*$scale),[int](($rect.Top+$rect.Bottom)/2-$bounds.Top))
        # Sample outside each rounded corner, plus the filled middle of the left edge.
        $inset = [Math]::Max(1, [Math]::Floor($Radius/5))*$scale
        foreach ($x in @(($rect.Left+$inset),($rect.Right-$inset))) {
            foreach ($y in @(($rect.Top+$inset),($rect.Bottom-$inset))) {
                $pixel = $bitmap.GetPixel([int]($x-$bounds.Left),[int]($y-$bounds.Top))
                if ($pixel.ToArgb() -ne $background.ToArgb()) { throw "Button lost its rounded corners: $Id in $Snapshot at $x,$y" }
            }
        }
        $surface = $bitmap.GetPixel([int]($rect.Left+4*$scale-$bounds.Left),[int](($rect.Top+$rect.Bottom)/2-$bounds.Top))
        if ($surface.ToArgb() -eq $background.ToArgb()) { throw "Button has no visible surface: $Id in $Snapshot" }
    } finally { $bitmap.Dispose() }
}

function Assert-NavTypeface([string]$Id) {
    $range = (Control $Id).GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern).DocumentRange
    $weight = $range.GetAttributeValue([System.Windows.Automation.TextPattern]::FontWeightAttribute)
    if ($weight -ne 400) { throw "Navigation text changed weight: $Id = $weight" }
    return @($range.GetAttributeValue([System.Windows.Automation.TextPattern]::FontNameAttribute),
        $range.GetAttributeValue([System.Windows.Automation.TextPattern]::FontSizeAttribute),$weight) -join '|'
}

function Test-Preferences {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    $managerHwnd = $script:process.MainWindowHandle
    Invoke-Control 'settings.open'
    Select-Theme '浅色'
    Select-Combo 'settings.accent' '蓝色'
    Select-Combo 'settings.close-behavior' '最小化为托盘'
    $frames = [Collections.Generic.List[object]]::new()
    (Control 'settings.save').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt 300) {
        $notice = Find-Control 'status'
        if ($notice -and -not $notice.Current.BoundingRectangle.IsEmpty) { $frames.Add(@{ms=$timer.ElapsedMilliseconds;top=$notice.Current.BoundingRectangle.Top}) }
        Start-Sleep -Milliseconds 10
    }
    $frames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath 'notice-enter.json') -Encoding UTF8
    if (($frames.top | Sort-Object -Unique).Count -lt 2) { throw 'Notice entrance did not produce intermediate positions.' }
    Assert-NoticeLayout '成功'
    $shortNotice = (Control 'status').Current.BoundingRectangle
    if ($shortNotice.Width/$scale -ge 480 -or $shortNotice.Height/$scale -gt 49) { throw 'Short notice is not compact and content-sized.' }
    Capture 'preferences-notice-success'
    $frames.Clear()
    (Control 'notice.dismiss').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $timer.Restart()
    while ($timer.ElapsedMilliseconds -lt 260) {
        $notice = Find-Control 'status'
        if ($notice -and -not $notice.Current.BoundingRectangle.IsEmpty) { $frames.Add(@{ms=$timer.ElapsedMilliseconds;top=$notice.Current.BoundingRectangle.Top}) }
        Start-Sleep -Milliseconds 10
    }
    $frames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath 'notice-exit.json') -Encoding UTF8
    if (($frames.top | Sort-Object -Unique).Count -lt 2 -or (Find-Control 'status')) { throw 'Notice exit did not animate and disappear.' }
    Wait-Config 'accent = "blue"'
    Wait-Config 'close_behavior = "tray"'
    Select-Combo 'settings.accent' '玫瑰红'
    Invoke-Control 'settings.cancel'
    if ((Control 'settings.accent').Current.Name -ne '主题色') { throw 'Accent control lost its accessible name.' }
    Capture 'preferences-settings-light'
    Invoke-Control 'settings.back'
    Capture 'preferences-workbench-light'
    $row = (Control 'settings.open').Current.BoundingRectangle
    $bounds = [WxManagerUiTest]::Bounds($managerHwnd)
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath 'preferences-workbench-light.png'))
    try {
        $pixel = $bitmap.GetPixel([int]($row.Left-$bounds.Left+8*$scale),[int](($row.Top+$row.Bottom)/2-$bounds.Top))
        if (($pixel.ToArgb() -band 0xffffff) -ne 0xd4d8e0) { throw 'Light settings surface did not gain the stronger neutral background.' }
    } finally { $bitmap.Dispose() }
    Assert-SettingsHover $false
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $launchProbePath
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Invoke-Control 'launch.default'
    Assert-NoticeLayout '信息'
    Capture 'preferences-notice-link-light'
    Click-Control 'notice.action'
    $null = Wait-Until { (Find-Control 'picker.back') -and -not (Find-Control 'status') } 'Light notice link did not open the picker.'
    Invoke-Control 'picker.back'
    Invoke-Control 'settings.open'
    Select-Theme '深色'
    Select-Combo 'settings.accent' '翡翠绿'
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Wait-Config 'accent = "green"'
    Capture 'preferences-settings-dark'
    Set-Input 'settings.count' '4'
    Click-Control 'Close'
    $null = Wait-Until { -not [WxManagerUiTest]::IsWindowVisible($managerHwnd) } 'Tray close did not hide the manager.'
    if ($script:process.HasExited) { throw 'Tray close terminated the application.' }
    $null = [WxManagerUiTest]::PostMessageW($managerHwnd,0x8003,[IntPtr]::Zero,[IntPtr]::new(0x10400))
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($managerHwnd) } 'Tray activation did not restore the manager.'
    if (-not (Control 'settings.save').Current.IsEnabled) { throw 'Tray roundtrip discarded the settings draft.' }
    Invoke-Control 'settings.cancel'
    Invoke-Control 'settings.back'
    $probe = Start-Probe
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $probeExecutablePath
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Bind-Probe $probe
    Click-Control 'Close'
    $null = Wait-Until { -not [WxManagerUiTest]::IsWindowVisible($managerHwnd) -and
        -not [WxManagerUiTest]::IsWindowVisible([WxManagerUiTest]::GetParent($probe.Hwnd)) } 'Tray close left the controlled carrier visible.'
    if (-not [WxManagerUiTest]::IsHosted($managerHwnd,$probe.Hwnd)) { throw 'Tray close lost the controlled binding.' }
    # Deliver Shell events only to this run's manager; never operate the user's taskbar icons.
    $null = [WxManagerUiTest]::PostMessageW($managerHwnd,0x8003,[IntPtr]::new(0x00c800c8),[IntPtr]::new(0x1007b))
    $null = Wait-Until { [WxManagerUiTest]::ClickTrayExit($managerHwnd,$script:process.Id) } 'Controlled tray menu did not expose its exit action.'
    if (-not $script:process.WaitForExit(10000) -or $script:process.ExitCode -ne 0) { throw 'Tray menu exit did not close cleanly.' }
    Assert-Restored $probe
    $script:process.Dispose()
    $script:process = $null
    Start-App
    Invoke-Control 'settings.open'
    Wait-Config 'accent = "green"'
    Select-Combo 'settings.close-behavior' '直接关闭应用'
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Set-Input 'settings.count' '5'
    Click-Control 'Close'
    $null = Control 'draft.discard'
    Close-Dialog
    if ($script:process.HasExited) { throw 'Canceling direct close lost the draft.' }
    Click-Control 'Close'
    Invoke-Control 'draft.discard'
    if (-not $script:process.WaitForExit(10000) -or $script:process.ExitCode -ne 0) { throw 'Direct close did not preserve the existing draft guard.' }
    $checks.Add('compact content-sized notice animates in and out; four accent presets persist and draft changes can be reverted')
    $checks.Add('light settings surface, dark/light appearance and full-width forms')
    $checks.Add('tray hide/restore preserves dirty draft and controlled binding; native tray menu exit restores external window; direct close retains draft guard')
    [ordered]@{passed=$true;scope='preferences-only';dpi=96*$scale;checks=@($checks)} |
        ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: preferences UI scenarios; artifacts: $runPath"
}

function Test-Polish {
    foreach ($mode in @(@('浅色','light'),@('深色','dark'))) {
        $dark = $mode[1] -eq 'dark'
        Invoke-Control 'settings.open'
        Select-Theme $mode[0]
        Invoke-Control 'settings.save'
        Assert-NoticeLayout '成功'
        Capture "polish-notice-success-$($mode[1])"
        if (-not $dark) {
            Start-Sleep -Milliseconds 2300
            $null = Wait-Until { -not (Find-Control 'status') } 'Ordinary success notification did not finish fading out.'
        }
        Dismiss-Notice
        Capture "polish-settings-$($mode[1])"
        $synced = $script:window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,'设置已同步'))
        if ($synced) { throw 'Settings still exposes the redundant synced label.' }
        Assert-SettingsPalette "polish-settings-$($mode[1])" $dark
        Assert-SettingsGroupsAndCount "polish-settings-$($mode[1])"
        Assert-SettingsLayout
        Scroll-Settings $true
        foreach ($id in @('配置与诊断.1','配置与诊断.2')) {
            $null = Wait-Until { [Math]::Abs((Control "settings.row.$id").Current.BoundingRectangle.Height-56*[WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0) -le 1 } "About action row does not share the settings row height: $id"
        }
        Capture "polish-about-$($mode[1])"
        Scroll-Settings
        Assert-UnifiedToolbar
        $back = (Control 'settings.back').Current.BoundingRectangle
        Assert-Hover @('settings.back') "polish-settings-back"
        Invoke-Control 'settings.back'
        if (-not (Find-Control 'container.select.2')) { Invoke-Control 'container.add'; Dismiss-Notice }
        Select-Container 0
        $typeface = Assert-NavTypeface 'container.name.1'
        Select-Container 1
        if ((Assert-NavTypeface 'container.name.1') -ne $typeface) { throw 'Navigation typeface changed after selection.' }
        Assert-Hover @('container.select.1','container.select.2','nav.toggle') "polish-$($mode[1])-navigation"
        foreach ($entry in @(@('container.select.1',$(if($dark){0x17181b}else{0xe9ebef}),$(if($dark){0x282a30}else{0xdde1e8})),
            @('container.select.2',$(if($dark){0x343740}else{0xccd3de}),$(if($dark){0x3b3e48}else{0xc3cbd7})))) {
            foreach ($frame in @(0,44)) {
                $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ("hover-polish-$($mode[1])-navigation-$($entry[0])-{0:D2}.png" -f $frame)))
                try {
                    $pixel = $bitmap.GetPixel([int](8*$scale),[int]($bitmap.Height/2))
                    if (($pixel.ToArgb()-band 0xffffff) -ne $entry[$(if($frame -eq 0){1}else{2})]) { throw "Navigation state does not use its distinct neutral surface: $($mode[1]) $($entry[0]) frame $frame" }
                } finally { $bitmap.Dispose() }
            }
        }
        Capture "polish-workbench-$($mode[1])"
        Assert-SettingsAlignment "polish-workbench-$($mode[1])"
        Assert-ButtonIcons "polish-workbench-$($mode[1])"
        Assert-UnifiedToolbar
        $samples = [System.Collections.Generic.List[double]]::new()
        $motionFrames = [System.Collections.Generic.List[object]]::new()
        $timer = [Diagnostics.Stopwatch]::StartNew()
        (Control 'nav.toggle').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        while ($timer.ElapsedMilliseconds -lt 350) {
            $before = (Control 'navigation').Current.BoundingRectangle
            $form = (Control 'content.form').Current.BoundingRectangle
            $after = (Control 'navigation').Current.BoundingRectangle
            if ($form.Left -lt [Math]::Min($before.Right,$after.Right)+31*$scale -or
                $form.Left -gt [Math]::Max($before.Right,$after.Right)+33*$scale) { throw 'Workspace layout lags behind the sidebar animation.' }
            $samples.Add($after.Width/$scale)
            $image = "sidebar-$($mode[1])-collapse-{0:D2}.png" -f $samples.Count
            [WxManagerUiTest]::Capture($script:process.MainWindowHandle,(Join-Path $runPath $image))
            $motionFrames.Add([ordered]@{ms=$timer.ElapsedMilliseconds; width=$after.Width/$scale; image=$image})
            Start-Sleep -Milliseconds 10
        }
        if (-not @($samples | Where-Object { $_ -gt 65 -and $_ -lt 239 }).Count) { throw 'Sidebar did not produce intermediate animation frames.' }
        $samples | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath "sidebar-$($mode[1])-frames.json") -Encoding UTF8
        $motionFrames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath "sidebar-$($mode[1])-images.json") -Encoding UTF8
        $typeface = Assert-NavTypeface 'container.number.1'
        Select-Container 0
        if ((Assert-NavTypeface 'container.number.1') -ne $typeface) { throw 'Compact navigation typeface changed after selection.' }
        Capture "polish-compact-$($mode[1])"
        Assert-SettingsAlignment "polish-compact-$($mode[1])"
        Assert-ButtonIcons "polish-compact-$($mode[1])"
        Invoke-Control 'picker.open'
        Capture "polish-picker-compact-$($mode[1])"
        Invoke-Control 'picker.back'
        (Control 'nav.toggle').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 50
        (Control 'nav.toggle').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 280
        if ([Math]::Abs((Control 'navigation').Current.BoundingRectangle.Width/$scale-64) -gt 1) { throw 'Interrupted sidebar animation did not reach its latest target.' }
        Invoke-Control 'nav.toggle'
        $null = Wait-Until { [Math]::Abs((Control 'navigation').Current.BoundingRectangle.Width/$scale-240) -le 1 } 'Sidebar did not finish expanding.'
        Invoke-Control 'picker.open'
        Capture "polish-picker-expanded-$($mode[1])"
        Invoke-Control 'picker.back'
        $checks.Add("$($mode[1]) soft surfaces, stable expanded/compact typeface, distinct hover frames, padded header and interruptible sidebar motion")
    }
    while (-not (Find-Control 'container.select.4')) { Invoke-Control 'container.add'; Dismiss-Notice }
    Select-Container 2
    Invoke-Control 'container.remove'
    $null = Wait-Until { -not (Find-Control 'container.select.3') } 'Removed window still exists.'
    Invoke-Control 'nav.toggle'
    foreach ($entry in @(@(1,'1'),@(2,'2'),@(4,'3'))) {
        if ((Control "container.number.$($entry[0])").Current.Name -ne $entry[1]) { throw 'Compact labels expose persistent IDs instead of contiguous row numbers.' }
    }
    Capture 'polish-renumbered-compact'
    Invoke-Control 'nav.toggle'
    Select-Container 0
    $checks.Add('group titles sit above their cards; count ink is centered; deleting ID 3 preserves IDs 1/2/4 but displays rows 1/2/3')
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $launchProbePath
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Invoke-Control 'launch.default'
    Assert-NoticeLayout '信息'
    Capture 'polish-notice-information'
    Start-Sleep -Milliseconds 2200
    Assert-NoticeLayout '信息'
    Click-Control 'notice.action'
    $null = Wait-Until { (Find-Control 'picker.back') -and -not (Find-Control 'status') } 'Inline notice action did not open the picker and clear the notice.'
    Invoke-Control 'picker.back'
    Invoke-Control 'settings.open'
    Set-Input 'settings.path' (Join-Path $runPath 'missing/Weixin.exe')
    Invoke-Control 'settings.save'
    Assert-NoticeLayout '错误'
    Capture 'polish-notice-error'
    Dismiss-Notice
    Invoke-Control 'settings.cancel'
    Invoke-Control 'settings.back'
    $probe = Start-Probe
    Invoke-Control 'settings.open'
    Set-Input 'settings.path' $probeExecutablePath
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Bind-Probe $probe
    foreach ($targetWidth in @(64,240)) {
        $frames = [System.Collections.Generic.List[object]]::new()
        $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
        $timer = [Diagnostics.Stopwatch]::StartNew()
        (Control 'nav.toggle').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        while ($timer.ElapsedMilliseconds -lt 350) {
            $before = (Control 'navigation').Current.BoundingRectangle
            $native = [WxManagerUiTest]::Bounds([WxManagerUiTest]::GetParent($probe.Hwnd))
            $after = (Control 'navigation').Current.BoundingRectangle
            $frames.Add([ordered]@{ms=$timer.ElapsedMilliseconds; before=$before.Right; native=$native.Left; after=$after.Right})
            if ($native.Left -lt [Math]::Min($before.Right,$after.Right)-$scale -or
                $native.Left -gt [Math]::Max($before.Right,$after.Right)+$scale -or
                $native.Right -ne $client.Right -or $native.Bottom -ne $client.Bottom) {
                $frames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath 'sidebar-content-failure.json')
                throw 'Native content separated from the animated navigation edge.'
            }
            Start-Sleep -Milliseconds 10
        }
        $frames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath "sidebar-content-$targetWidth.json")
        if (-not @($frames | Where-Object { $_.native-$client.Left -gt 65*$scale -and $_.native-$client.Left -lt 239*$scale }).Count) { throw 'No intermediate native content frames were observed.' }
        $null = Wait-Until { [Math]::Abs((Control 'navigation').Current.BoundingRectangle.Width/$scale-$targetWidth) -le 1 -and
            [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle,$probe.Hwnd) } 'Controlled content does not fit after sidebar motion.'
    }
    if (-not [WxManagerUiTest]::OwnedWindow($probe.Hwnd,$probe.Process.Id) -or
        -not [WxManagerUiTest]::PostMessageW($probe.Hwnd,0x10,[IntPtr]::Zero,[IntPtr]::Zero)) { throw 'Could not close the controlled probe.' }
    $null = Wait-Until { $probe.Process.HasExited } 'Controlled probe did not close.'
    Assert-NoticeLayout '警告'
    Capture 'polish-notice-warning'
    Dismiss-Notice
    $checks.Add('four notification kinds align their icon, text and close action; launch notice persists and native content fits after sidebar motion')
    Test-TallTitlebar
}

function Test-SingleSettings {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    Stop-App
    [IO.File]::WriteAllText($configPath,"launch_count = 2`ntheme = 'dark'`nhide_wechat_titlebar = false`ncontainers = ['窗口 1']`n",[Text.UTF8Encoding]::new($false))
    Start-App
    $probe = Start-Probe
    Bind-Probe $probe
    [WxManagerUiTest]::VerifyTitlebarCrop($script:process.MainWindowHandle,$script:process.Id,$probe.Hwnd,$probe.Process.Id)
    foreach ($mode in @(@('深色','dark'),@('浅色','light'))) {
        Invoke-Control 'settings.open'
        if ((Find-Control 'navigation') -or (Find-Control 'settings.sections') -or (Find-Control 'settings.hide-titlebar')) { throw 'Settings retains obsolete navigation or titlebar toggle.' }
        Select-Theme $mode[0]
        Assert-SettingsLayout
        Assert-UnifiedToolbar
        Capture "single-settings-$($mode[1])"
        Set-Input 'settings.count' '5'
        Scroll-Settings $true
        if ((Control 'about.config').Current.IsOffscreen) { throw 'About is not reachable by scrolling.' }
        Capture "single-about-$($mode[1])"
        Invoke-Control 'settings.save'
        Wait-Config 'launch_count = 5'
        Wait-Config 'hide_wechat_titlebar = true'
        Dismiss-Notice
        Scroll-Settings
        Set-Input 'settings.count' '6'
        Invoke-Control 'settings.back'
        $null = Control 'draft.discard'
        Close-Dialog
        Invoke-Control 'settings.cancel'
        Invoke-Control 'settings.back'
        $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($probe.Hwnd) } 'Settings did not restore native content.'
        Click-Control 'container.rename'
        Set-Input 'container.name' "回归-$($mode[1])"
        Invoke-Control 'container.save'
        Dismiss-Notice
        Click-Control 'container.remove'
        $null = Control 'container.confirm-remove'
        Close-Dialog
        $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($probe.Hwnd) } 'Canceling removal did not restore native content.'
        Capture "single-actions-$($mode[1])"
        $checks.Add("$($mode[1]): centered single settings page, About scrolling, save/cancel/unsaved guard, direct rename/remove and native visibility")
    }
    Invoke-Control 'container.remove'
    Invoke-Control 'container.confirm-remove'
    Dismiss-Notice
    Assert-Restored $probe
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' (Join-Path $runPath 'missing/Weixin.exe')
    Invoke-Control 'settings.save'
    Wait-Status '请选择存在'
    if (-not (Control 'settings.path').Current.HasKeyboardFocus) { throw 'Invalid path did not receive keyboard focus.' }
    Dismiss-Notice
    Set-Input 'settings.path' $launchProbePath
    Set-Input 'settings.count' '2'
    Select-Combo 'settings.accent' '蓝色'
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Assert-NavigationActions
    Click-Control 'launch.options'
    Set-Input 'launch.count' '3'
    Click-Control 'launch.once'
    Wait-Status '已提交 3 个启动请求'
    $null = Wait-Until { @(Get-ChildItem -LiteralPath $runPath -Filter 'launch-start-*.txt').Count -eq 3 } 'Single launch did not start three fixture processes.'
    Wait-Config 'launch_count = 2'
    Dismiss-Notice
    if ((Control 'launch.options').Current.Name -notmatch '默认2个') { throw 'Temporary count changed saved default label.' }
    Click-Control 'launch.default'
    Wait-Status '已提交 2 个启动请求'
    $null = Wait-Until { @(Get-ChildItem -LiteralPath $runPath -Filter 'launch-start-*.txt').Count -eq 5 } 'Default launch did not start two fixture processes.'
    Dismiss-Notice
    foreach ($cycle in 1..3) {
        Invoke-Control 'nav.toggle'
        Assert-NavigationActions
        Click-Control 'launch.options'
        $panel = (Control 'popup.panel').Current.BoundingRectangle
        $trigger = (Control 'launch.options').Current.BoundingRectangle
        if ([Math]::Abs($trigger.Top-$panel.Bottom-8*$scale) -gt $scale) { throw 'Compact popup is not above Play.' }
        Capture "footer-compact-$cycle"
        Invoke-Control 'launch.options'
        Invoke-Control 'nav.toggle'
        Capture "footer-expanded-$cycle"
        Assert-ButtonCorners "footer-expanded-$cycle"
        Assert-ButtonCorners "footer-expanded-$cycle" 'settings.open' 12
    }
    if (-not [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle,[IntPtr]::Zero,0,0,960,640,0x16)) { throw 'Could not resize controlled manager.' }
    Invoke-Control 'settings.open'
    Assert-SettingsLayout
    Capture 'settings-minimum'
    Scroll-Settings $true
    Capture 'about-minimum'
    if ((Control 'about.config').Current.IsOffscreen) { throw 'About is not reachable at minimum size.' }
    Invoke-Control 'settings.back'
    Assert-NavigationActions
    $checks.Add('Independent footer segments launch three temporary and two default fixture processes; default remains two; compact popup, repeated native corners, centered settings/About at minimum size')
    Stop-App
    [ordered]@{passed=$true;scope='settings-only';checks=@($checks)} | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: single settings page and direct toolbar actions; artifacts: $runPath"
}
function Test-Menus {
    Assert-ControlHeight @('window.pin','container.rename','container.remove') 32
    $pinIdentity = (Control 'window.pin').GetRuntimeId() -join ','
    Invoke-Control 'window.pin'
    Invoke-Control 'settings.open'
    if (((Control 'window.pin').GetRuntimeId() -join ',') -ne $pinIdentity) { throw 'Settings replaced the persistent pin control.' }
    if ((Control 'window.pin').Current.Name -ne '取消置顶') { throw 'Settings lost the persistent pin action.' }
    Invoke-Control 'window.pin'
    Invoke-Control 'settings.back'
    if (((Control 'window.pin').GetRuntimeId() -join ',') -ne $pinIdentity) { throw 'Returning from settings replaced the pin control.' }
    (Control 'container.add').SetFocus()
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle,$script:process.Id,0xBC,$true)
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle,$script:process.Id,0x71,$false)
    if ((Find-Control 'settings.form') -or (Find-Control 'container.name')) { throw 'Removed application shortcuts still trigger actions.' }
    Invoke-Control 'picker.open'
    Assert-ControlHeight @('window.pin') 32
    Invoke-Control 'window.pin'
    Invoke-Control 'picker.back'
    Invoke-Control 'window.pin'
    $checks.Add('Persistent 32 DIP pin action works on workbench, settings and picker; F2 and Ctrl+comma no longer trigger actions')
    foreach ($i in 1..2) { Invoke-Control 'container.add' }
    $remove = (Control 'container.remove').Current.BoundingRectangle
    [WxManagerUiTest]::ClickManagerAt($script:process.MainWindowHandle,$script:process.Id,
        [int](($remove.Left+$remove.Right)/2),[int](($remove.Top+$remove.Bottom)/2),8)
    $null = Wait-Until { -not (Find-Control 'container.select.1') -and -not (Find-Control 'container.select.2') -and -not (Find-Control 'container.select.3') } 'Repeated pointer clicks did not remove all empty windows.'
    foreach ($id in @('container.rename','container.remove')) {
        if ((Control $id).Current.IsEnabled) { throw "Empty workspace action must be disabled: $id" }
    }
    Capture 'toolbar-empty-after-repeated-remove'
    Invoke-Control 'window.pin'
    if ((Control 'window.pin').Current.Name -ne '取消置顶') { throw 'Empty workspace lost the pin action.' }
    Invoke-Control 'window.pin'
    $checks.Add('Repeated stationary pointer clicks remove three empty windows without maximizing, including clicks after the last removal')
    Invoke-Control 'container.add'
    $probe = Start-Probe
    Bind-Probe $probe
    $toolbarIdentity = @{}
    foreach ($id in @('container.rename','container.remove','window.pin')) {
        $toolbarIdentity[$id] = (Control $id).GetRuntimeId() -join ','
    }
    Invoke-Control 'container.add'
    foreach ($id in $toolbarIdentity.Keys) {
        if (((Control $id).GetRuntimeId() -join ',') -ne $toolbarIdentity[$id]) { throw "Adding a window replaced toolbar control: $id" }
    }
    Invoke-Control 'container.remove'
    foreach ($id in $toolbarIdentity.Keys) {
        if (((Control $id).GetRuntimeId() -join ',') -ne $toolbarIdentity[$id]) { throw "Returning to the attached window replaced toolbar control: $id" }
    }
    $checks.Add('Toolbar actions retain their native control identity when adding/removing navigation rows and switching settings')
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    foreach ($mode in @(@('深色','dark'),@('浅色','light'))) {
        Invoke-Control 'settings.open'
        Select-Theme $mode[0]
        if ((Control 'settings.save').Current.IsEnabled) { Invoke-Control 'settings.save' }
        Dismiss-Notice
        Invoke-Control 'settings.back'
        $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($probe.Hwnd) } 'Settings did not restore the controlled content.'
        $before = [WxManagerUiTest]::Bounds($probe.Hwnd)
        Assert-NavigationActions
        Assert-ControlHeight @('window.pin','window.detach') 32
        Capture "menu-toolbar-$($mode[1])"
        Assert-FooterInk "menu-toolbar-$($mode[1])"
        Assert-ButtonCorners "menu-toolbar-$($mode[1])" 'window.detach' 8
        Assert-ButtonCorners "menu-toolbar-$($mode[1])" 'window.pin' 8
        foreach ($cycle in 1..4) {
            Invoke-Control 'window.pin'
            $snapshot = "pin-corners-$($mode[1])-$cycle"
            Capture $snapshot
            Assert-ButtonCorners $snapshot 'window.pin' 8
        }
        $checks.Add("$($mode[1]): native 8 DIP toolbar corners survive repeated pin/unpin style changes")
        Assert-ControlHeight @('container.rename','container.remove') 32
        Invoke-Control 'container.rename'
        $null = Control 'container.name'
        if ([WxManagerUiTest]::IsWindowVisible($probe.Hwnd)) { throw 'Native content overlaps rename dialog.' }
        Close-Dialog
        $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($probe.Hwnd) -and (Probe-Edit $probe).Current.HasKeyboardFocus } 'Rename dialog did not restore input.'
        [WxManagerUiTest]::ClickProbeButton($script:process.MainWindowHandle,$script:process.Id,$probe.Hwnd,$probe.Process.Id)
        $null = Wait-Until { -not (Find-Control 'popup.panel') } 'Focusing native content did not dismiss menu.'
        foreach ($compact in @($false,$true)) {
            if ($compact) { Invoke-Control 'nav.toggle' }
            Invoke-Control 'launch.options'
            $panel = (Control 'popup.panel').Current.BoundingRectangle
            $trigger = (Control 'launch.options').Current.BoundingRectangle
            if ([Math]::Abs($trigger.Top-$panel.Bottom-8*$scale) -gt $scale) { throw 'Launch menu must open 8 DIP above its trigger.' }
            if (-not [WxManagerUiTest]::IsWindowVisible($probe.Hwnd)) { throw 'Launch menu hid native content.' }
            Assert-NavigationActions
            Assert-OverlayBorder 'popup.panel' (16*$scale)
            $countRect = (Control 'launch.count').Current.BoundingRectangle
            [WxManagerUiTest]::ClickManagerAt($script:process.MainWindowHandle,$script:process.Id,[int]($countRect.Left+24*$scale),[int](($countRect.Top+$countRect.Bottom)/2))
            Set-Input 'launch.count' '4'
            Capture "menu-launch-$($mode[1])-$compact"
            Invoke-Control 'launch.options'
            if ($compact) { Invoke-Control 'nav.toggle' }
        }
        $checks.Add("$($mode[1]): compact toolbar icons, aligned settings, menu alignment, native visibility/geometry, hit testing, toggle dismissal and focus restoration")
    }
    Invoke-Control 'window.pin'
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    Capture 'menu-toolbar-pinned'
    Invoke-Control 'window.pin'
    Invoke-Control 'window.detach'
    Dismiss-Notice
    Assert-Restored $probe
    Stop-App
    foreach ($count in @(0,50)) {
        $names = if ($count) { (1..$count | ForEach-Object { "'窗口 $_'" }) -join ',' } else { '' }
        [IO.File]::WriteAllText($configPath,"launch_count = 2`ntheme = 'dark'`ncontainers = [$names]`n",[Text.UTF8Encoding]::new($false))
        Start-App
        foreach ($compact in @($false,$true)) {
            if ($compact) { Invoke-Control 'nav.toggle' }
            Assert-NavigationActions
            Invoke-Control 'launch.options'
            $panel = (Control 'popup.panel').Current.BoundingRectangle
            $trigger = (Control 'launch.options').Current.BoundingRectangle
            if ([Math]::Abs($trigger.Top-$panel.Bottom-8*$scale) -gt $scale) { throw 'Popup lost its bottom footer anchor.' }
            Invoke-Control 'launch.options'
            if ($count -eq 50) {
                $scroll = (Control 'containers').GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
                $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, 100)
                $lastId = if ($compact) { 'container.number.50' } else { 'container.select.50' }
                $null = Wait-Until { -not (Control $lastId).Current.IsOffscreen } 'Last window row is unreachable.'
                Assert-NavigationActions
            }
            Capture "footer-$count-$compact"
        }
        Stop-App
    }
    $checks.Add('Footer actions stay 16 DIP from the bottom with zero or 50 windows; long lists scroll and popup follows its trigger in both sidebar modes')
    [ordered]@{passed=$true;scope='menus-only';dpi=96*$scale;checks=@($checks)} |
        ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: targeted menus and toolbar; artifacts: $runPath"
}

function Test-Refinement {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    foreach ($mode in @(@('浅色','light'),@('深色','dark'))) {
        Invoke-Control 'settings.open'
        Select-Theme $mode[0]
        if ((Control 'settings.save').Current.IsEnabled) { Invoke-Control 'settings.save' }
        Dismiss-Notice
        $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
        $back = (Control 'settings.back').Current.BoundingRectangle
        if ([Math]::Abs($back.Height-40*$scale) -gt $scale -or [Math]::Abs($back.Top-$client.Top-4*$scale) -gt $scale) {throw 'Back action did not recover its 40 DIP surface with top spacing.'}
        $form = (Control 'settings.form').Current.BoundingRectangle
        $save = (Control 'settings.save').Current.BoundingRectangle
        Assert-SettingsLayout
        Capture "refinement-settings-$($mode[1])"
        Invoke-Control 'settings.back'
        $logo = (Control 'navigation.logo').Current.BoundingRectangle
        $brand = (Control 'navigation.brand').Current.BoundingRectangle
        $toggle = (Control 'nav.toggle').Current.BoundingRectangle
        $title = (Control 'workspace.title').Current.BoundingRectangle
        if ([Math]::Abs($logo.Width-32*$scale) -gt $scale -or $brand.Left-$logo.Right -lt 7*$scale -or
            [Math]::Abs($toggle.Height-40*$scale) -gt $scale -or [Math]::Abs($toggle.Top-$client.Top-12*$scale) -gt $scale -or
            ($logo.Top+$logo.Bottom-$title.Top-$title.Bottom)/2 -lt 6*$scale) {throw 'Left header size, logo gap or independent vertical position is incorrect.'}
        Assert-NativeCaptions
        Capture "refinement-workbench-$($mode[1])"
        Assert-NavigationActions
        $row = (Control 'settings.open').Current.BoundingRectangle
        $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath "refinement-workbench-$($mode[1]).png"))
        try {
            $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
            $pixel = $bitmap.GetPixel([int]($row.Left-$bounds.Left+8*$scale),[int](($row.Top+$row.Bottom)/2-$bounds.Top))
            $expected = if ($mode[1] -eq 'dark') {0x282a30} else {0xd4d8e0}
            if (($pixel.ToArgb() -band 0xffffff) -ne $expected) {throw 'Settings does not have its persistent background.'}
        } finally {$bitmap.Dispose()}
        $checks.Add("$($mode[1]) independent padded left header, logo gap, centered settings column and square settings icon with persistent background")
    }
    while (-not (Find-Control 'container.select.5')) { Invoke-Control 'container.add'; Dismiss-Notice }
    Select-Container 0
    Start-Sleep -Milliseconds 250
    $samples = [Collections.Generic.List[object]]::new()
    $timer = [Diagnostics.Stopwatch]::StartNew()
    (Control 'container.select.5').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    while ($timer.ElapsedMilliseconds -lt 330) {
        foreach($index in 0..4) {
            $surface = Find-Control "navigation.surface.$index"
            if ($surface) {
                $rect = $surface.Current.BoundingRectangle
                if ($rect.Height -gt 0) { $samples.Add([ordered]@{ms=$timer.ElapsedMilliseconds;index=$index;top=$rect.Top;height=$rect.Height}) }
            }
        }
    }
    $samples | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath 'navigation-sweep.json')
    if (-not @($samples | Where-Object {$_.index -in @(1,2,3)}).Count) {throw 'Active navigation surface did not sweep across intermediate entries.'}
    Capture 'refinement-navigation-selected'
    $frames = [Collections.Generic.List[object]]::new()
    $timer = [Diagnostics.Stopwatch]::StartNew()
    (Control 'nav.toggle').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    do {
        $name = 'refinement-collapse-{0:D2}.png' -f $frames.Count
        [WxManagerUiTest]::Capture($script:process.MainWindowHandle,(Join-Path $runPath $name))
        $width = (Control 'navigation').Current.BoundingRectangle.Width/$scale
        $frames.Add([ordered]@{ms=$timer.ElapsedMilliseconds;width=$width;image=$name})
    } while ($timer.ElapsedMilliseconds -lt 320)
    $frames | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runPath 'refinement-collapse.json')
    if (-not @($frames | Where-Object {$_.width -gt 65 -and $_.width -lt 239}).Count) {throw 'No intermediate sidebar collapse frames were captured.'}
    Capture 'refinement-compact'
    Invoke-Control 'nav.toggle'
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' (Join-Path $runPath 'missing/Weixin.exe')
    $before = (Control 'settings.form').Current.BoundingRectangle
    Invoke-Control 'settings.save'
    Assert-NoticeLayout '错误'
    if (Find-Control 'settings.error') {throw 'Settings error was duplicated above the form.'}
    $after = (Control 'settings.form').Current.BoundingRectangle
    if ($after.Top -ne $before.Top) {throw 'Settings error shifted the form.'}
    Capture 'refinement-error'
    Invoke-Control 'settings.cancel'
    Dismiss-Notice
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $probeExecutablePath
    $probe = Start-Probe
    Invoke-Control 'settings.save'
    Dismiss-Notice
    Invoke-Control 'settings.back'
    Bind-Probe $probe
    foreach($pinned in @($false,$true)) {
        if ($pinned) { Invoke-Control 'window.pin' }
        Capture "refinement-embedded-$pinned"
        $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
        foreach($id in @('window.pin','window.detach')) {
            $rect = (Control $id).Current.BoundingRectangle
            if ([Math]::Abs($rect.Height-32*$scale) -gt $scale -or $rect.Top-$client.Top -lt 7*$scale -or $rect.Bottom-$client.Top -gt 41*$scale) {throw "Embedded toolbar action has insufficient spacing: $id"}
        }
    }
    Invoke-Control 'window.pin'
    $checks.Add('active navigation surface sweeps intermediate rows; sidebar compact surface, notification-only settings errors and compact embedded actions')
    Invoke-Control 'window.detach'
    Dismiss-Notice
    Assert-Restored $probe
    $checks.Add('controlled embedded window still restores after compact toolbar actions')
    Assert-Hover @('settings.open','nav.toggle') 'refinement-final'
    Stop-App
    [ordered]@{passed=$true;scope='refinement-only';dpi=96;checks=@($checks)} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: $($checks.Count) targeted refinement scenarios; artifacts: $runPath"
}

function Test-TallTitlebar {
    foreach ($mode in @(@('深色','dark'),@('浅色','light'))) {
        Invoke-Control 'settings.open'
        Select-Theme $mode[0]
        if ((Control 'settings.save').Current.IsEnabled) { Invoke-Control 'settings.save' }
        Dismiss-Notice
        Capture "titlebar-settings-$($mode[1])"
        Assert-UnifiedToolbar
        Assert-WindowSeparators "titlebar-settings-$($mode[1])"
        Invoke-Control 'settings.back'
        foreach ($compact in @($false,$true)) {
            if ($compact) { Invoke-Control 'nav.toggle' }
            Assert-NativeCaptions
            Assert-UnifiedToolbar
            $snapshot = "titlebar-$($mode[1])-$compact"
            Capture $snapshot
            Assert-WindowSeparators $snapshot
            if (-not $compact) { Assert-ButtonCorners $snapshot }
            if ($compact) { Invoke-Control 'nav.toggle' }
        }
        foreach ($cycle in 1..2) {
            $snapshot = "launch-reexpanded-$($mode[1])-$cycle"
            Capture $snapshot
            Assert-ButtonCorners $snapshot
            if ($cycle -eq 1) {
                Invoke-Control 'nav.toggle'
                Invoke-Control 'nav.toggle'
            }
        }
        Assert-Hover @('Minimize','Maximize','Close') "titlebar-$($mode[1])"
        $checks.Add("$($mode[1]) native caption buttons align in expanded, compact and settings views and keep stable hover frames")
    }
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Controlled manager did not enter foreground for title dragging.'
    $title = (Control 'workspace.title').Current.BoundingRectangle
    $more = (Control 'container.rename').Current.BoundingRectangle
    [WxManagerUiTest]::DragTitlebar($script:process.MainWindowHandle,$script:process.Id,
        [int](($title.Right+$more.Left)/2),[int](($title.Top+$title.Bottom)/2))
    Assert-UnifiedToolbar
    Click-Control 'Maximize'
    $null = Wait-Until { [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and (Find-Control 'Restore') } 'Native maximize did not complete.'
    Assert-NativeCaptions
    Assert-UnifiedToolbar
    Capture 'titlebar-maximized'
    Invoke-Control 'picker.open'
    Capture 'picker-maximized'
    Invoke-Control 'picker.back'
    Assert-WindowSeparators 'titlebar-maximized'
    Click-Control 'Minimize'
    $null = Wait-Until { [WxManagerUiTest]::IsIconic($script:process.MainWindowHandle) } 'Native minimize did not complete.'
    $null = [WxManagerUiTest]::ShowWindowAsync($script:process.MainWindowHandle,3)
    $null = Wait-Until { [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and (Find-Control 'Restore') } 'Controlled manager did not return maximized.'
    Click-Control 'Restore'
    $null = Wait-Until { -not [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) } 'Native restore did not complete.'
    Assert-UnifiedToolbar
    $checks.Add('native minimize, maximize, restore and title dragging retain the shared titlebar center')
    $probe = Start-Probe
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $probeExecutablePath
    if ((Control 'settings.save').Current.IsEnabled) { Invoke-Control 'settings.save' }
    Invoke-Control 'settings.back'
    Bind-Probe $probe
    if (-not [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle,$probe.Hwnd)) { throw 'Native content does not start below the 48 DIP titlebar.' }
    Dismiss-Notice
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Controlled manager did not regain foreground before gesture testing.'
    [WxManagerUiTest]::VerifyEmbeddedGestures($script:process.MainWindowHandle,$script:process.Id,$probe.Hwnd,$probe.Process.Id)
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) -and [WxManagerUiTest]::ProbeButtonReady($probe.Hwnd,$probe.Process.Id,1) } 'Controlled client button is not ready after gesture testing.'
    [WxManagerUiTest]::ClickProbeButton($script:process.MainWindowHandle,$script:process.Id,$probe.Hwnd,$probe.Process.Id,1)
    $checks.Add('embedded custom sidebar drag and edge resize are blocked while client button input remains usable')
    if (-not [WxManagerUiTest]::SetWindowPos($probe.Hwnd,[IntPtr]::Zero,17,23,340,300,0x14)) { throw 'Could not simulate controlled target self-resizing.' }
    if (-not [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle,$probe.Hwnd)) { throw 'Target move/resize escaped the synchronous geometry guard.' }
    $checks.Add('client drag and direct position/size requests remain constrained before the initiating call returns')
    $beforeResize = [WxManagerUiTest]::Bounds($probe.Hwnd)
    Click-Control 'Maximize'
    $null = Wait-Until { [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle,$probe.Hwnd) } 'Embedded content did not follow manager maximize.'
    $afterResize = [WxManagerUiTest]::Bounds($probe.Hwnd)
    if ($afterResize.Right-$afterResize.Left -le $beforeResize.Right-$beforeResize.Left) { throw 'Manager resize did not enlarge embedded content.' }
    Click-Control 'Restore'
    $null = Wait-Until { -not [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle,$probe.Hwnd) } 'Embedded content did not follow manager restore.'
    $checks.Add('manager maximize/restore alone resizes embedded content, which continues to fill the carrier')
    $checks.Add('embedded controlled content fills the area below the 48 DIP titlebar and notice remains at 64 DIP')
    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '4'
    Click-Control 'Close'
    $null = Control 'draft.discard'
    Close-Dialog
    if ($script:process.HasExited) { throw 'Canceling native close lost the unsaved draft.' }
    Click-Control 'Close'
    Invoke-Control 'draft.discard'
    if (-not $script:process.WaitForExit(10000) -or $script:process.ExitCode -ne 0) { throw 'Native close did not complete through the draft guard.' }
    Assert-Restored $probe
    $checks.Add('native close keeps draft cancel/discard protection and restores the controlled external window')
    [ordered]@{ passed = $true; scope = $(if ($PolishOnly) { 'polish-only' } else { 'titlebar-only' }); dpi = [WxManagerUiTest]::GetDpiForWindow($probe.Hwnd); checks = @($checks) } |
        ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: $($checks.Count) targeted UI scenarios; artifacts: $runPath"
}

function Stop-App {
    if (-not $script:process.CloseMainWindow()) { throw 'Could not close the test window normally.' }
    if (-not $script:process.WaitForExit(10000)) { throw 'Test application did not exit normally.' }
    if ($script:process.ExitCode -ne 0) { throw "Application exited with code $($script:process.ExitCode)." }
    $script:process.Dispose()
    $script:process = $null
}

function Capture([string]$Name) {
    $checkToolbar = $Name -in @('workbench','workbench-light','collapsed','settings-design','settings-light','settings-dark','settings-minimum','minimum-long-name','connection','embedded','maximized','many-windows','many-windows-collapsed')
    if ($Name -ne 'failure') {
        $null = Wait-Until {
            $refresh = Find-Control 'desktop.refresh'
            -not $refresh -or $refresh.Current.IsEnabled
        } 'Desktop candidates did not finish arranging before the visual check.'
    }
    Start-Sleep -Milliseconds 200
    if ($checkToolbar) { Assert-UnifiedToolbar }
    if ($Name -ne 'failure') {
        $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
        $workspaceLeft = Workspace-Left
        $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
        foreach ($id in @('content.form','picker.form','settings.form')) {
            $form = Find-Control $id
            if (-not $form -or $form.Current.IsOffscreen) { continue }
            $rect = $form.Current.BoundingRectangle
            if ($id -eq 'settings.form') {
                $expectedWidth = [Math]::Min(800*$scale, $client.Right-$workspaceLeft-48*$scale)
                if ([Math]::Abs($rect.Width-$expectedWidth) -gt $scale -or [Math]::Abs(($rect.Left+$rect.Right-$workspaceLeft-$client.Right)/2) -gt $scale) {
                    throw "Settings column is not centered at max 800 DIP: $Name ($rect)"
                }
                continue
            }
            if ([Math]::Abs($rect.Left-$workspaceLeft-32*$scale) -gt $scale -or
                [Math]::Abs($client.Right-$rect.Right-32*$scale) -gt $scale) {
                throw "Page does not fill the workspace with 32 DIP side margins: $id ($Name)"
            }
        }
    }
    [WxManagerUiTest]::Capture($script:process.MainWindowHandle, (Join-Path $runPath ($Name + '.png')))
    if ($Name -ne 'failure') { Assert-LabelIcons $Name }
    if ($checkToolbar) { Assert-WindowSeparators $Name }
}

function Start-Probe {
    $fixturePath = $probeExecutablePath
    New-Item -ItemType Directory -Path (Split-Path -Parent $fixturePath) -Force | Out-Null
    if (-not (Test-Path -LiteralPath $fixturePath)) {
        Copy-Item -LiteralPath $executablePath -Destination $fixturePath
    }
    $marker = Join-Path $runPath ([guid]::NewGuid().ToString('N') + '.txt')
    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $fixturePath
    $info.Arguments = '--probe-window "' + $marker + '"'
    $info.WorkingDirectory = $runPath
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
    $child = [System.Diagnostics.Process]::Start($info)
    $probe = [pscustomobject]@{ Process = $child; Hwnd = [IntPtr]::Zero; Style = $null; ExStyle = $null; Bounds = $null }
    $probes.Add($probe)
    $null = Wait-Until {
        if ($child.HasExited) { throw 'Controlled probe exited before creating its window.' }
        if (-not (Test-Path -LiteralPath $marker)) { return $false }
        $raw = (Get-Content -LiteralPath $marker -Raw -Encoding UTF8).Trim()
        if ($raw -notmatch '^\d+$') { return $false }
        $probe.Hwnd = [IntPtr]::new([long]$raw)
        [WxManagerUiTest]::OwnedWindow($probe.Hwnd, $child.Id)
    } 'Controlled probe did not publish a window owned by its process.'
    $probe.Style = [WxManagerUiTest]::GetWindowLongPtr($probe.Hwnd, -16)
    $probe.ExStyle = [WxManagerUiTest]::GetWindowLongPtr($probe.Hwnd, -20)
    $probe.Bounds = [WxManagerUiTest]::Bounds($probe.Hwnd)
    return $probe
}

function Bind-Probe($Probe) {
    Invoke-Control 'picker.open'
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::ListItem)
    $item = Wait-Until {
        foreach ($candidate in $script:window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)) {
            $label = $candidate.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Group))
            if ($label -and $label.Current.AutomationId.StartsWith('window.candidate.') -and
                $label.Current.Name -match "PID $($Probe.Process.Id)(\D|$)") { return $candidate }
        }
    } 'Controlled window was not listed under its own PID.'
    $item.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    if ([WxManagerUiTest]::IsHosted($script:process.MainWindowHandle, $Probe.Hwnd)) { throw 'Selecting a candidate bound without confirmation.' }
    Invoke-Control 'picker.connect'
    $null = Wait-Until {
        [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle, $Probe.Hwnd)
    } 'UI binding did not reparent the controlled window.'
    Wait-Status '已连接'
    Assert-FloatingNotice
    Start-Sleep -Milliseconds 150
    Assert-OverlayBorder 'status' ((Control 'status').Current.BoundingRectangle.Height/2)
    $beforeNotice = [WxManagerUiTest]::Bounds([WxManagerUiTest]::GetParent($Probe.Hwnd))
    Dismiss-Notice
    $afterNotice = [WxManagerUiTest]::Bounds([WxManagerUiTest]::GetParent($Probe.Hwnd))
    foreach ($edge in @('Left','Top','Right','Bottom')) {
        if ($beforeNotice.$edge -ne $afterNotice.$edge) { throw 'Success feedback moved the embedded viewport.' }
    }
    $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $rail = (Control 'navigation').Current.BoundingRectangle
    if ([Math]::Abs($afterNotice.Top-$client.Top-48*$scale) -gt $scale -or
        [Math]::Abs($afterNotice.Left-$rail.Right) -gt $scale -or
        $afterNotice.Right -ne $client.Right -or $afterNotice.Bottom -ne $client.Bottom -or
        (Find-Control 'workspace.frame')) { throw 'Embedded viewport does not fill the unframed workspace.' }
}

function Assert-UnifiedToolbar {
    $pin = (Control 'window.pin').Current.BoundingRectangle
    $caption = (Control 'Minimize').Current.BoundingRectangle
    if ($pin.Right -gt $caption.Left) { throw 'Pin action overlaps the native caption buttons.' }
    foreach ($id in @('container.rename','container.remove','window.detach')) {
        $other = Find-Control $id
        if ($other -and $other.Current.BoundingRectangle.Right -gt $pin.Left) { throw 'Pin must be the rightmost application action.' }
    }
    if (Find-Control 'settings.back') {
        if (Find-Control 'navigation') { throw 'Settings still has a sidebar.' }
        $back = (Control 'settings.back').Current.BoundingRectangle
        $title = (Control 'workspace.title').Current.BoundingRectangle
        $caption = (Control 'Minimize').Current.BoundingRectangle
        $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
        foreach ($rect in @($back,$title)) {
            if ([Math]::Abs(($rect.Top+$rect.Bottom-$caption.Top-$caption.Bottom)/2) -gt 2*$scale) { throw 'Settings header is not centered.' }
        }
        return
    }
    if ($script:window.Current.Name -ne '微信管理器') { throw 'Taskbar window title must remain fixed.' }
    $null = Wait-Until {
        $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
        $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
        $rail = (Control 'navigation').Current.BoundingRectangle
        $title = (Control 'workspace.title').Current.BoundingRectangle
        [Math]::Abs($rail.Top-$client.Top) -le $scale -and
            [Math]::Abs($title.Left-$rail.Right-32*$scale) -le $scale -and
            $title.Bottom -le $client.Top+48*$scale
    } 'Unified toolbar did not finish arranging after the window moved or navigation changed.'
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
    $rail = (Control 'navigation').Current.BoundingRectangle
    $title = (Control 'workspace.title').Current.BoundingRectangle
    $action = Find-Control 'nav.toggle'
    if (-not $action) { $action = Control 'settings.back' }
    $rect = $action.Current.BoundingRectangle
    $minimize = (Control 'Minimize').Current.BoundingRectangle
    $captionCenter = ($minimize.Top+$minimize.Bottom)/2
    foreach ($id in @('workspace.title','workspace.connection','navigation.logo','navigation.brand','nav.toggle','settings.back','window.pin','window.detach','container.rename','Maximize','Restore','Close')) {
        $item = Find-Control $id
        if (-not $item -or $item.Current.IsOffscreen) { continue }
        $bounds = $item.Current.BoundingRectangle
        $expectedCenter = $captionCenter
        if ($id -in @('navigation.logo','navigation.brand','nav.toggle','settings.back')) { $expectedCenter = $client.Top+32*$scale }
        if ($id -eq 'navigation.brand') { $expectedCenter -= 2*$scale }
        if ([Math]::Abs(($bounds.Top+$bounds.Bottom)/2-$expectedCenter) -gt 1.5*$scale) {
            throw "Titlebar content does not share the padded toolbar center line: $id"
        }
    }
    if ([Math]::Abs($rail.Top-$client.Top) -gt $scale -or
        [Math]::Abs($title.Left-$rail.Right-32*$scale) -gt $scale -or
        $title.Bottom -gt $client.Top+48*$scale -or $rect.Bottom -gt $client.Top+64*$scale -or
        [Math]::Abs($rect.Top-$client.Top-12*$scale) -gt 1.5*$scale) { throw 'Independent sidebar header or workspace titlebar is misaligned.' }
    $more = Find-Control 'container.rename'
    if ($more) {
        $right = $more.Current.BoundingRectangle
        if ($right.Right -gt $minimize.Left -or [Math]::Abs(($right.Top+$right.Bottom)/2-$captionCenter) -gt 1.5*$scale) {
            throw 'Toolbar actions overlap system buttons or have different center lines.'
        }
    }
}

function Assert-WindowSeparators([string]$Snapshot) {
    if (Find-Control 'settings.back') { Assert-UnifiedToolbar; return }
    $client = [WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)
    $windowBounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $rail = (Control 'navigation').Current.BoundingRectangle
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot + '.png')))
    try {
        $x = [int]($rail.Right-$windowBounds.Left-[Math]::Ceiling($scale/2))
        $expected = $bitmap.GetPixel($x,[int]($rail.Top-$windowBounds.Top+8*$scale)).ToArgb()
        # The first physical row is the system-owned resize border, outside XAML content.
        foreach ($offset in @(1,8,24,40,47,48,96)) {
            if ($bitmap.GetPixel($x,[int]($client.Top-$windowBounds.Top+$offset*$scale)).ToArgb() -ne $expected) {
                throw "Sidebar divider does not reach the window top continuously: $Snapshot ($offset DIP)"
            }
        }
        $y = [int]($rail.Top+48*$scale-$windowBounds.Top-[Math]::Ceiling($scale/2))
        foreach ($offset in @(1,24,120)) {
            if ($bitmap.GetPixel([int]($rail.Right-$windowBounds.Left+$offset*$scale),$y).ToArgb() -ne $expected) {
                throw "Workspace titlebar has no bottom separator: $Snapshot"
            }
        }
        $centers = @{}
        foreach ($id in @('Minimize','Maximize','Restore','Close','workspace.title','container.rename')) {
            $control = Find-Control $id
            if (-not $control -or $control.Current.IsOffscreen) { continue }
            $rect = $control.Current.BoundingRectangle
            $inset = if ($id -in @('workspace.title','navigation.brand')) { 0 } else { [int](8*$scale) }
            try {
                $centers[$id] = [WxManagerUiTest]::InkCenter($bitmap,
                    [int]($rect.Left-$windowBounds.Left),[int]($rect.Top-$windowBounds.Top),
                    [int]$rect.Width,[int]$rect.Height,$inset)
            } catch { throw "Could not measure caption glyph $id ($Snapshot): $($_.Exception.Message)" }
        }
        foreach ($id in $centers.Keys) {
            $expectedCenter = $centers['Minimize']
            if ([Math]::Abs($centers[$id]-$expectedCenter) -gt 1.5*$scale) {
                throw "Visible caption glyphs have different optical centers: $id ($Snapshot), center=$($centers[$id]), caption=$($centers['Minimize'])"
            }
        }
        $brandCenters = @{}
        foreach ($id in @('navigation.logo','navigation.brand')) {
            $control = Find-Control $id
            if (-not $control -or $control.Current.IsOffscreen) { continue }
            $rect = $control.Current.BoundingRectangle
            $brandCenters[$id] = [WxManagerUiTest]::InkCenter($bitmap,
                [int]($rect.Left-$windowBounds.Left),[int]($rect.Top-$windowBounds.Top),
                [int]$rect.Width,[int]$rect.Height,0)
        }
        if ($brandCenters.Count -eq 2 -and
            [Math]::Abs($brandCenters['navigation.logo']-$brandCenters['navigation.brand']) -gt $scale) {
            throw "Logo and brand text have different visible centers: $Snapshot ($($brandCenters | ConvertTo-Json -Compress))"
        }
    } finally { $bitmap.Dispose() }
}

function Click-Control([string]$Id) {
    $control = Control $Id
    if ($Id -notin @('Minimize','Maximize','Restore','Close')) { $control.SetFocus() }
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate the controlled manager.'
    Start-Sleep -Milliseconds 150
    $rect = (Control $Id).Current.BoundingRectangle
    [WxManagerUiTest]::ClickManagerAt($script:process.MainWindowHandle, $script:process.Id,
        [int](($rect.Left+$rect.Right)/2), [int](($rect.Top+$rect.Bottom)/2))
}

function Assert-DialogActions([string]$Confirm) {
    Assert-ControlHeight @('CloseButton',$Confirm)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $cancel = (Control 'CloseButton').Current.BoundingRectangle
    $save = (Control $Confirm).Current.BoundingRectangle
    if ([Math]::Abs($cancel.Top-$save.Top) -gt $scale -or
        [Math]::Abs($cancel.Width-$save.Width) -gt $scale -or
        [Math]::Abs($save.Left-$cancel.Right-8*$scale) -gt $scale) { throw 'Dialog actions must share one row and equal sizes.' }
}

function Assert-SettingsPalette([string]$Snapshot, [bool]$Dark) {
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $form = (Control 'settings.form').Current.BoundingRectangle
    $theme = Layout-Bounds 'settings.theme'
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot + '.png')))
    try {
        $expected = if ($Dark) { @(0x101114,0x1d1e22) } else { @(0xf3f4f6,0xf9fafb) }
        $points = @(
            @(($form.Right+16*$scale),$form.Top),
            @(($form.Left+8*$scale),(($theme.Top+$theme.Bottom)/2))
        )
        for ($i=0; $i -lt $points.Count; $i++) {
            $pixel = $bitmap.GetPixel([int]($points[$i][0]-$bounds.Left),[int]($points[$i][1]-$bounds.Top))
            if (($pixel.ToArgb() -band 0xffffff) -ne $expected[$i]) { throw "Theme surface does not follow the selected palette: $Snapshot, role $i" }
        }
    } finally { $bitmap.Dispose() }
}

function Select-Container([int]$Index) {
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate the test manager before selecting a container.'
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::ListItem)
    $items = (Control 'containers').FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)
    if ($Index -ge $items.Count) { throw "Container index is missing: $Index" }
    $items[$Index].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
}

function Scroll-Settings([bool]$Bottom = $false) {
    $scroll = (Control 'settings.scroll').GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    if ($scroll.Current.VerticallyScrollable) { $scroll.SetScrollPercent(-1, $(if ($Bottom) { 100 } else { 0 })) }
    Start-Sleep -Milliseconds 150
}

function Workspace-Left {
    $rail = Find-Control 'navigation'
    if ($rail) { return $rail.Current.BoundingRectangle.Right }
    return ([WxManagerUiTest]::ClientBounds($script:process.MainWindowHandle)).Left
}
function Assert-NavigationActions {
    $rail = (Control 'navigation').Current.BoundingRectangle
    $settings = (Control 'settings.open').Current.BoundingRectangle
    $options = (Control 'launch.options').Current.BoundingRectangle
    $list = (Control 'containers').Current.BoundingRectangle
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)/96.0
    Assert-ControlHeight @('settings.open','launch.options')
    if ([Math]::Abs($settings.Width-40*$scale) -gt $scale -or
        [Math]::Abs($rail.Right-$settings.Right-12*$scale) -gt $scale) { throw 'Settings must be a 40 DIP square inset 12 DIP horizontally.' }
    if ($rail.Width -lt 100*$scale) {
        if ((Find-Control 'launch.default') -or [Math]::Abs($options.Width-40*$scale) -gt $scale -or
            [Math]::Abs($settings.Top-$options.Bottom-8*$scale) -gt $scale -or
            [Math]::Abs($settings.Left-$options.Left) -gt $scale) { throw 'Compact footer must stack Play above Settings.' }
        $top = $options.Top
    } else {
        $launch = (Control 'launch.group').Current.BoundingRectangle
        if ([Math]::Abs($launch.Left-$rail.Left-12*$scale) -gt $scale -or
            [Math]::Abs($launch.Top-$settings.Top) -gt $scale -or
            [Math]::Abs($settings.Left-$launch.Right-8*$scale) -gt $scale) { throw 'Expanded footer must align launch left and settings right.' }
        $top = $launch.Top
    }
    $footer = (Control 'navigation.footer').Current.BoundingRectangle
    if ((-not $list.IsEmpty -and $list.Bottom -gt $footer.Top) -or
        [Math]::Abs($footer.Bottom-$rail.Bottom) -gt $scale) { throw "Footer must stay below the independent window list: footer=$footer list=$list rail=$rail" }
    if ([Math]::Abs($top-$footer.Top-16*$scale) -gt $scale -or
        [Math]::Abs($rail.Bottom-$settings.Bottom-16*$scale) -gt $scale) { throw 'Footer actions must stay 16 DIP from the bottom in both sidebar modes.' }
}
function Layout-Bounds([string]$Id) {
    $control = Control $Id
    $rect = $control.Current.BoundingRectangle
    if ($control.Current.ControlType -eq [System.Windows.Automation.ControlType]::ComboBox) {
        # The locked WinUI ComboBox peer reports 4 DIP beyond each visible edge.
        $inset = 4 * [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
        $rect.Inflate(-$inset, -$inset)
    }
    return $rect
}

function Assert-ControlHeight([string[]]$Ids, [double]$Height = 40) {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    foreach ($id in $Ids) {
        $null = Wait-Until {
            $control = Find-Control $id
            if (-not $control) { return $false }
            $rect = Layout-Bounds $id
            -not $control.Current.IsOffscreen -and [Math]::Abs($rect.Height-$Height*$scale) -le $scale
        } "Control does not use the expected $Height DIP height: $id"
    }
}

function Assert-ButtonPalette([bool]$Dark) {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $mode = if ($Dark) { 'dark' } else { 'light' }
    $primary = 0x5e6ad2
    $primaryHover = 0x5e6ad2
    $secondary = if ($Dark) { 0x23252b } else { 0xf9fafb }
    $secondaryHover = if ($Dark) { 0x282a30 } else { 0xdde1e8 }
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate manager for button colors.'
    $null = Wait-Until { (Control 'desktop.refresh').Current.IsEnabled } 'Desktop scan did not finish before checking button colors.'
    Start-Sleep -Milliseconds 200
    (Control 'picker.open').SetFocus()
    $null = Wait-Until { (Control 'picker.open').Current.HasKeyboardFocus } 'Primary button cannot receive keyboard focus.'
    $viewport = (Control 'workspace.viewport').Current.BoundingRectangle
    $normalPath = Join-Path $runPath ("buttons-$mode-normal.png")
    [WxManagerUiTest]::HoverCapture($script:process.MainWindowHandle,$script:process.Id,
        [int]($viewport.Right-4*$scale),[int]($viewport.Bottom-4*$scale),$normalPath)
    $bitmap = [Drawing.Bitmap]::FromFile($normalPath)
    try {
        $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
        $rows = (Control 'containers').FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.PropertyCondition]::new(
                [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::ListItem))
        foreach ($row in $rows) {
            if ($row.Current.IsOffscreen) { continue }
            $selected = $row.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected
            $expected = if ($selected) { if ($Dark) { 0x343740 } else { 0xccd3de } }
                else { if ($Dark) { 0x17181b } else { 0xe9ebef } }
            $rect = $row.Current.BoundingRectangle
            $pixel = $bitmap.GetPixel([int]($rect.Left-$bounds.Left+8*$scale),[int](($rect.Top+$rect.Bottom)/2-$bounds.Top))
            if (($pixel.ToArgb() -band 0xffffff) -ne $expected) {
                throw "Navigation selection must use neutral surfaces: $mode"
            }
        }
    } finally { $bitmap.Dispose() }
    foreach ($id in @('picker.open','picker.crosshair')) {
        $rect = (Control $id).Current.BoundingRectangle
        $primaryAction = $id -ne 'picker.crosshair'
        $hoverPath = Join-Path $runPath ("buttons-$mode-$id-hover.png")
        $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
        [WxManagerUiTest]::HoverCapture($script:process.MainWindowHandle,$script:process.Id,
            [int](($rect.Left+$rect.Right)/2),[int](($rect.Top+$rect.Bottom)/2),$hoverPath)
        $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
        foreach ($entry in @(@($normalPath,$(if($primaryAction){$primary}else{$secondary})),
            @($hoverPath,$(if($primaryAction){$primaryHover}else{$secondaryHover})))) {
            $bitmap = [Drawing.Bitmap]::FromFile($entry[0])
            try {
                $pixel = $bitmap.GetPixel([int]($rect.Left-$bounds.Left+8*$scale),[int](($rect.Top+$rect.Bottom)/2-$bounds.Top))
                if (($pixel.ToArgb() -band 0xffffff) -ne $entry[1]) {
                    throw "Button background deviates from reference: $mode $id $($entry[0])"
                }
            } finally { $bitmap.Dispose() }
        }
    }
}

function Assert-SettingsLayout {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    Assert-ControlHeight @('settings.theme','settings.path-mode','settings.count','settings.save','settings.cancel','settings.back')
    $theme = Layout-Bounds 'settings.theme'
    foreach ($id in @('settings.path-mode','settings.count','settings.accent')) {
        $rect = Layout-Bounds $id
        if ([Math]::Abs($rect.Left-$theme.Left) -gt $scale -or
            [Math]::Abs($rect.Right-$theme.Right) -gt $scale) { throw "Settings field edges are not aligned: $id" }
    }
    $form = (Control 'settings.form').Current.BoundingRectangle
    $title = (Control 'workspace.title').Current.BoundingRectangle
    $save = (Control 'settings.save').Current.BoundingRectangle
    $cancel = (Control 'settings.cancel').Current.BoundingRectangle
    if ([Math]::Abs($theme.Width-240*$scale) -gt $scale -or
        [Math]::Abs($theme.Right-$form.Right+16*$scale) -gt $scale -or
        [Math]::Abs($save.Left-$cancel.Right-8*$scale) -gt $scale -or
        [Math]::Abs($form.Right-$save.Right-16*$scale) -gt $scale) {
        throw 'Settings field width, page alignment, or footer spacing deviates from the design variables.'
    }
    $backControl = Control 'settings.back'
    $back = $backControl.Current.BoundingRectangle
    $textChild = $backControl.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text))
    if ($textChild -or $backControl.Current.Name -ne '返回工作台' -or
        [Math]::Abs($back.Width-40*$scale) -gt $scale -or
        [Math]::Abs($back.Left-$form.Left) -gt $scale -or
        [Math]::Abs($title.Left-$back.Right-8*$scale) -gt $scale) { throw 'Settings back must be icon-only, accessible and aligned with the content column.' }
    foreach ($id in @('settings.group.外观','settings.group.微信启动','settings.group.窗口行为','settings.group.关于',
        'settings.label.主题','settings.label.主题色','settings.label.程序位置','settings.label.默认启动数量','settings.label.点击窗口关闭按钮时',
        'settings.launch-help','settings.window-help','settings.footer','about.project')) {
        $item = Control $id
        if ($item.Current.IsOffscreen) { continue }
        if ([Math]::Abs($item.Current.BoundingRectangle.Left-$form.Left-16*$scale) -gt $scale) { throw "Settings text lost its shared start line: $id" }
    }
    $firstAccent = (Control 'settings.accent.0').Current.BoundingRectangle
    $lastAccent = (Control 'settings.accent.3').Current.BoundingRectangle
    if ([Math]::Abs($firstAccent.Left-$theme.Left) -gt $scale -or
        [Math]::Abs($lastAccent.Right-$theme.Right) -gt $scale) { throw 'Accent choices do not fill the common control column.' }
}

function Assert-SettingsRowClick {
    foreach ($position in @('left','center','right')) {
        $row = (Control 'settings.open').Current.BoundingRectangle
        $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
        $x = switch ($position) {
            'left' { $row.Left+2*$scale }
            'center' { ($row.Left+$row.Right)/2 }
            'right' { $row.Right-2*$scale }
        }
        $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
        $null = Wait-Until { [WxManagerUiTest]::GetForegroundWindow() -eq $script:process.MainWindowHandle } 'Could not activate manager before clicking settings.'
        [WxManagerUiTest]::ClickManagerAt($script:process.MainWindowHandle, $script:process.Id, [int]$x, [int](($row.Top+$row.Bottom)/2))
        $null = Control 'settings.form'
        Invoke-Control 'settings.back'
    }
}

function Assert-SettingsHover([bool]$Dark) {
    Assert-Hover @('settings.open') "settings-$(if ($Dark) {'dark'} else {'light'})"
}
function Assert-Hover([string[]]$Ids, [string]$Context, [int]$Frames = 45) {
    # A probe shown without activation can cover the already-foreground manager.
    if (-not [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle,[IntPtr]::Zero,0,0,0,0,0x13)) {
        throw 'Could not bring the controlled manager above its probes for hover sampling.'
    }
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate manager for hover frames.'
    foreach ($id in $Ids) {
        $control = Wait-Until {
            $item = Find-Control $id
            if ($item -and -not $item.Current.IsOffscreen -and
                $item.Current.BoundingRectangle.Width -gt 0 -and $item.Current.BoundingRectangle.Height -gt 0) { return $item }
        } "Hover control is not visible: $id"
        $rect = $control.Current.BoundingRectangle
        $null = Wait-Until {
            $rect = $control.Current.BoundingRectangle
            [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) -and
                [WxManagerUiTest]::OwnedPoint([int](($rect.Left+$rect.Right)/2),[int](($rect.Top+$rect.Bottom)/2),$script:process.Id)
        } "Hover point is not owned by the controlled manager: $id"
        $rect = $control.Current.BoundingRectangle
        $null = Wait-Until { [WxManagerUiTest]::PointerReleased() } 'Mouse button is still held before controlled hover.'
        [WxManagerUiTest]::HoverFrames($script:process.MainWindowHandle,$script:process.Id,
            [int]$rect.Left,[int]$rect.Top,[int]$rect.Width,[int]$rect.Height,
            (Join-Path $runPath "hover-$Context-$id"),$Frames,$false)
        if ($id -in @('settings.count','launch.count')) {
            $buttons = $control.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.PropertyCondition]::new(
                    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Button))
            if ($buttons.Count -ne 2) { throw "Expected two native spin buttons inside $id" }
            for ($index=0; $index -lt $buttons.Count; $index++) {
                $spin = $buttons[$index].Current.BoundingRectangle
                [WxManagerUiTest]::HoverFrames($script:process.MainWindowHandle,$script:process.Id,
                    [int]$spin.Left,[int]$spin.Top,[int]$spin.Width,[int]$spin.Height,
                    (Join-Path $runPath "hover-$Context-$id-spin-$index"),$Frames)
            }
        }
    }
}

function Assert-WorkbenchHover([string]$Mode) {
    Dismiss-Notice
    Assert-Hover @('nav.toggle','container.add','container.select.1','launch.default','launch.options',
        'settings.open','picker.open','picker.crosshair','container.rename','Minimize','Maximize','Close') $Mode
    Assert-Hover @('desktop.refresh') "$Mode-poll" 380
    Assert-Hover @('container.rename','container.remove') "$Mode-menu"
    Invoke-Control 'container.rename'
    Assert-Hover @('container.save','CloseButton') "$Mode-dialog"
    Close-Dialog
    Invoke-Control 'launch.options'
    Assert-Hover @('launch.once','launch.count') "$Mode-launch-menu"
    Invoke-Control 'launch.options'
    Invoke-Control 'nav.toggle'
    Assert-Hover @('nav.toggle','container.add','launch.options','settings.open') "$Mode-compact"
    Invoke-Control 'nav.toggle'
    Invoke-Control 'settings.open'
    Assert-Hover @('settings.back','settings.save','settings.cancel','settings.discover',
        'settings.theme.0','settings.path-mode','settings.count') "$Mode-settings"
    Select-Combo 'settings.path-mode' '指定路径'
    Assert-Hover @('settings.browse') "$Mode-settings-path"
    Select-Combo 'settings.path-mode' '自动发现'
    Scroll-Settings $true
    Assert-Hover @('about.config','about.log','about.project') "$Mode-about"
    Scroll-Settings
    Invoke-Control 'settings.back'
    $checks.Add("$Mode buttons retain stable background, border and ink through early hover frames; refresh stays stable through background polling")
}

function Assert-ContainerRow([int]$Id, [string]$State) {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $name = (Control "container.name.$Id").Current.BoundingRectangle
    $status = Control "container.state.$Id"
    $rect = $status.Current.BoundingRectangle
    $row = (Control "container.item.$Id").Current.BoundingRectangle
    if ($status.Current.Name -ne $State -or $name.Right -gt $rect.Left -or $name.Height -gt 20*$scale -or
        [Math]::Abs(($name.Top+$name.Bottom)-($rect.Top+$rect.Bottom)) -gt 4 -or
        $rect.Right -gt $row.Right) { throw 'Container name and status are not aligned on the same row.' }
}

function Assert-CompactNavigation {
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $list = Control 'containers'
    $bounds = $list.Current.BoundingRectangle
    $center = ($bounds.Left+$bounds.Right)/2
    $rows = $list.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        Where-Object { $_.Current.AutomationId.StartsWith('container.item.') -and -not $_.Current.IsOffscreen -and
            $_.Current.BoundingRectangle.Height -ge 48*$scale-1 }
    if (-not $rows) { throw 'Compact navigation has no visible rows.' }
    foreach ($row in $rows) {
        $text = $row.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,
                [System.Windows.Automation.ControlType]::Text))
        if ($text.Count -ne 2) { throw 'Compact row must retain its number and status.' }
        foreach ($label in $text) {
            $rect = $label.Current.BoundingRectangle
            if ($rect.Width -lt 20*$scale -or $rect.Left -lt $bounds.Left -or $rect.Right -gt $bounds.Right -or
                [Math]::Abs(($rect.Left+$rect.Right)/2-$center) -gt $scale) {
                throw "Compact row text is clipped or shifted right: $($row.Current.AutomationId)"
            }
        }
    }
    foreach ($id in @('container.add','launch.options','settings.open','nav.toggle')) {
        $rect = (Control $id).Current.BoundingRectangle
        if ([Math]::Abs(($rect.Left+$rect.Right)/2-$center) -gt $scale) { throw "Compact action is not centered: $id" }
    }
}

function Assert-ButtonIcons([string]$Snapshot) {
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot + '.png')))
    try {
        foreach ($id in @('container.add','launch.options','nav.toggle','container.rename','desktop.refresh','launch.default','settings.open','notice.dismiss')) {
            $control = Find-Control $id
            if (-not $control -or $control.Current.IsOffscreen) { continue }
            $rect = $control.Current.BoundingRectangle
            if ($rect.Width -gt 40*$scale+1) { continue }
            $left = [int]($rect.Left - $bounds.Left)
            $top = [int]($rect.Top - $bounds.Top)
            $width = [int]$rect.Width
            $height = [int]$rect.Height
            if ($left -lt 0 -or $top -lt 0 -or $width -le 0 -or $height -le 0 -or
                $left+$width -gt $bitmap.Width -or $top+$height -gt $bitmap.Height) { throw "Icon button is outside the window: $id" }
            $inset = [int][Math]::Ceiling(4*$scale)
            $bg = $bitmap.GetPixel($left+$inset+1, $top+$inset+1)
            $minX = $width; $maxX = -1; $minY = $height; $maxY = -1
            $columns = [bool[]]::new($width)
            for ($y = $inset; $y -lt $height-$inset; $y++) {
                for ($x = $inset; $x -lt $width-$inset; $x++) {
                    $pixel = $bitmap.GetPixel($left+$x, $top+$y)
                    $contrast = [Math]::Max([Math]::Abs($pixel.R-$bg.R),
                        [Math]::Max([Math]::Abs($pixel.G-$bg.G), [Math]::Abs($pixel.B-$bg.B)))
                    if ($contrast -le 60) { continue }
                    $columns[$x] = $true
                    $minX = [Math]::Min($minX,$x); $maxX = [Math]::Max($maxX,$x)
                    $minY = [Math]::Min($minY,$y); $maxY = [Math]::Max($maxY,$y)
                }
            }
            $inkWidth = $maxX-$minX+1; $inkHeight = $maxY-$minY+1
            if ($maxX -lt 0 -or $inkWidth -gt 17*$scale -or $inkHeight -gt 17*$scale -or
                [Math]::Abs(($minX+$maxX+1-$width)/2) -gt 1.5*$scale -or
                [Math]::Abs(($minY+$maxY+1-$height)/2) -gt 1.5*$scale) { throw "Icon is oversized or off-center: $id ($Snapshot)" }
            if ($id -eq 'container.add' -and [Math]::Abs($inkWidth-$inkHeight) -gt [Math]::Ceiling($scale)) {
                throw "The plus icon is clipped: $Snapshot"
            }
            if ($id -eq 'nav.toggle') {
                if ([Math]::Abs($inkWidth-16*$scale) -gt $scale -or
                    [Math]::Abs($inkHeight-16*$scale) -gt $scale) { throw "Sidebar icon must have a square 16 DIP outline: $Snapshot" }
                $rightEdge = 0
                for ($y=$minY; $y -le $maxY; $y++) {
                    $pixel = $bitmap.GetPixel($left+$maxX,$top+$y)
                    if ([Math]::Max([Math]::Abs($pixel.R-$bg.R),[Math]::Max([Math]::Abs($pixel.G-$bg.G),[Math]::Abs($pixel.B-$bg.B))) -gt 60) { $rightEdge++ }
                }
                if ($rightEdge -lt $inkHeight/2) { throw "Sidebar icon's right outline is clipped: $Snapshot" }
            }
            if ($id -eq 'desktop.refresh') {
                $lowerArc = $false
                $center = [int][Math]::Round(($minX+$maxX)/2)
                for ($y=[int][Math]::Max($minY,$maxY-2*$scale); $y -le $maxY; $y++) {
                    for ($x=[int][Math]::Max($minX,$center-$scale); $x -le [Math]::Min($maxX,$center+$scale); $x++) {
                        $pixel = $bitmap.GetPixel($left+$x,$top+$y)
                        if ([Math]::Max([Math]::Abs($pixel.R-$bg.R),[Math]::Max([Math]::Abs($pixel.G-$bg.G),[Math]::Abs($pixel.B-$bg.B))) -gt 60) { $lowerArc = $true }
                    }
                }
                if (-not $lowerArc) { throw "Refresh icon's lower arc is clipped: $Snapshot" }
            }

        }
    } finally { $bitmap.Dispose() }
}

function Assert-LabelIcons([string]$Snapshot) {
    $bounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    $scale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    $bitmap = [Drawing.Bitmap]::FromFile((Join-Path $runPath ($Snapshot + '.png')))
    try {
        foreach ($id in @('launch.default','settings.open','settings.back','picker.crosshair','picker.refresh','window.pin','window.detach')) {
            $control = Find-Control $id
            if (-not $control -or $control.Current.IsOffscreen) { continue }
            $rect = $control.Current.BoundingRectangle
            if ($rect.Width -le 48*$scale) { continue }
            if ($id -eq 'settings.open' -and $rect.Width -lt 100*$scale) { continue }
            $notice = Find-Control 'status'
            if ($notice -and $rect.IntersectsWith($notice.Current.BoundingRectangle)) { continue }
            $text = $control.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
                [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text))
            if (-not $text) { throw "Icon label is missing: $id" }
            $label = $text.Current.BoundingRectangle
            $slot = if ($id -in @('launch.default','settings.back')) { 24 } else { 20 }
            $x = if ($id -eq 'settings.open') { $rect.Left+12*$scale } else { $label.Left-$slot*$scale }
            $iconSize = if ($id -in @('window.pin','window.detach')) { 12 } else { 16 }
            $y = ($label.Top+$label.Bottom)/2-($iconSize/2+1)*$scale
            if ($x -lt $rect.Left -or $x+$iconSize*$scale -gt $label.Left -or $y -lt $rect.Top -or $y+$iconSize*$scale -gt $rect.Bottom) {
                throw "Icon is outside its label bounds: $id ($Snapshot)"
            }
            $left=[int][Math]::Round($x-$bounds.Left); $top=[int][Math]::Round($y-$bounds.Top)
            $size=[int][Math]::Round($iconSize*$scale)
            if ($left -lt 0 -or $top -lt 0 -or $left+$size -ge $bitmap.Width -or $top+$size -ge $bitmap.Height) { throw "Icon is outside the screenshot: $id" }
            $bg=$bitmap.GetPixel($left-1,$top)
            $ink=0
            # Native TitleBar dims its glyphs while the embedded window owns activation.
            $threshold = if ($id -in @('window.pin','window.detach')) { 32 } else { 60 }
            for($dy=0;$dy -lt $size;$dy++) {
                for($dx=0;$dx -lt $size;$dx++) {
                    $pixel=$bitmap.GetPixel($left+$dx,$top+$dy)
                    if ([Math]::Max([Math]::Abs($pixel.R-$bg.R),[Math]::Max([Math]::Abs($pixel.G-$bg.G),[Math]::Abs($pixel.B-$bg.B))) -gt $threshold) { $ink++ }
                }
            }
            if ($ink -lt 8*$scale) { throw "Icon is blank or covered: $id ($Snapshot)" }
        }
    } finally { $bitmap.Dispose() }
}

function Close-Dialog {
    $condition = [System.Windows.Automation.AndCondition]::new(
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::AutomationIdProperty,'CloseButton'),
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Button))
    $button = Wait-Until { $script:window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition) } 'Dialog close button not found.'
    $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

function Probe-Edit($Probe) {
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($Probe.Hwnd)
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ClassNameProperty, 'Edit')
    return $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Assert-Restored($Probe) {
    if ($Probe.Process.HasExited -or -not [WxManagerUiTest]::OwnedWindow($Probe.Hwnd, $Probe.Process.Id)) {
        throw 'Restoration closed a controlled external process.'
    }
    $parent = [WxManagerUiTest]::GetParent($Probe.Hwnd)
    $style = [WxManagerUiTest]::GetWindowLongPtr($Probe.Hwnd, -16)
    $exStyle = [WxManagerUiTest]::GetWindowLongPtr($Probe.Hwnd, -20)
    if ($parent -ne [IntPtr]::Zero -or $style -ne $Probe.Style -or $exStyle -ne $Probe.ExStyle) {
        throw "Window parent or styles were not restored: parent=$parent, style=$style (expected $($Probe.Style)), exStyle=$exStyle (expected $($Probe.ExStyle))."
    }
    $bounds = [WxManagerUiTest]::Bounds($Probe.Hwnd)
    foreach ($edge in @('Left', 'Top', 'Right', 'Bottom')) {
        if ($bounds.$edge -ne $Probe.Bounds.$edge) { throw "Window placement was not restored: $edge" }
    }
}

try {
    Start-App
    if ($SettingsOnly) { Test-SingleSettings; return }
    if ($PreferencesOnly) { Test-Preferences; return }
    if ($MenusOnly) { Test-Menus; return }
    if ($RefinementOnly) { Test-Refinement; return }
    if ($PolishOnly) {
        Test-Polish
        return
    }
    if ($TitlebarOnly) {
        Test-TallTitlebar
        return
    }
    $backupPath = Join-Path (Split-Path -Parent $configPath) 'config.before-ui-redesign.toml'
    if ([IO.File]::ReadAllText($backupPath) -ne $legacyConfig) { throw 'Original configuration was not backed up before upgrade.' }
    $checks.Add('old configuration upgrades without changing original backup')
    if (-not [WxManagerUiTest]::HasIcon($script:process.MainWindowHandle)) { throw 'Application icon was not loaded from its executable directory.' }
    $checks.Add('application icon loads from an independent working directory')
    Capture 'workbench'
    Assert-ButtonIcons 'workbench'
    Assert-NavigationActions
    $checks.Add('sidebar text shares its start line and settings retains 12 DIP side and bottom margins')
    Assert-UnifiedToolbar
    Assert-ControlHeight @('container.add','launch.options','nav.toggle')
    Assert-ControlHeight @('window.pin','container.rename','container.remove') 32
    Assert-ControlHeight @('launch.default')
    if (Find-Control 'window.connect') { throw 'Duplicate titlebar connection action must be removed.' }
    Assert-ControlHeight @('picker.open','picker.crosshair')
    Assert-ControlHeight @('settings.open')
    $checks.Add('workbench uses 40 DIP action targets and 48 DIP navigation with add below collapse')
    $checks.Add('navigation and header icons fit their buttons and show complete glyphs')
    Click-Control 'container.rename'
    $null = Control 'container.name'
    Close-Dialog
    Click-Control 'nav.toggle'
    $null = Wait-Until { (Control 'nav.toggle').Current.Name -eq '展开导航栏' } 'Unified toolbar toggle did not receive the click.'
    Click-Control 'nav.toggle'
    $null = Wait-Until { (Control 'nav.toggle').Current.Name -eq '收起导航栏' } 'Unified toolbar toggle did not expand.'
    $checks.Add('unified 48 DIP Tall toolbar aligns navigation and title and delivers actual action clicks before system buttons')
    $checks.Add('independent left header retains top spacing while workspace actions align with native caption controls')
    Start-Sleep -Milliseconds 250
    $title = (Control 'workspace.connection').Current.BoundingRectangle
    $connect = (Control 'container.rename').Current.BoundingRectangle
    [WxManagerUiTest]::DragTitlebar($script:process.MainWindowHandle, $script:process.Id,
        [int](($title.Right+$connect.Left)/2), [int](($title.Top+$title.Bottom)/2))
    Assert-UnifiedToolbar
    $checks.Add('unified titlebar blank space moves the controlled manager through actual pointer dragging')
    (Control 'container.add').SetFocus()
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle, $script:process.Id, 0xBC, $true)
    if (Find-Control 'settings.form') { throw 'Removed Ctrl+comma shortcut still opens settings.' }
    (Control 'container.add').SetFocus()
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle, $script:process.Id, 0x71, $false)
    if (Find-Control 'container.name') { throw 'Removed F2 shortcut still opens rename.' }
    $checks.Add('Ctrl+comma and F2 no longer trigger application actions')
    Invoke-Control 'container.add'
    $name = '自动化回归_工作微信'
    Invoke-Control 'container.rename'
    Assert-DialogActions 'container.save'
    Set-Input 'container.name' $name
    Assert-ControlHeight @('container.name','container.save')
    Invoke-Control 'container.save'
    Wait-Config ([regex]::Escape($name))
    $null = Wait-Until { (Control 'workspace.title').Current.Name -eq $name } 'Container title did not update.'
    Assert-FloatingNotice
    Capture 'notification-success'
    Assert-ButtonIcons 'notification-success'
    $null = Wait-Until { $null -eq (Find-Control 'status') } 'Success notification did not time out.'
    $checks.Add('success notifications float at the top center and close automatically')
    $checks.Add('add container and rename through direct toolbar action and dialog')
    $checks.Add('dialog cancel and confirm share one row with equal size and 8 DIP spacing')
    Assert-ContainerRow 2 '未连接'
    $checks.Add('container name and connection badge share one aligned row')
    (Control 'container.select.2').SetFocus()
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle, $script:process.Id, 0x24, $false)
    $null = Wait-Until { (Control 'workspace.title').Current.Name -eq '窗口 1' } 'Home did not select the first navigation row.'
    [WxManagerUiTest]::PressKey($script:process.MainWindowHandle, $script:process.Id, 0x28, $false)
    $null = Wait-Until { (Control 'workspace.title').Current.Name -eq $name } 'Arrow navigation did not select the next row.'
    $checks.Add('native navigation retains Home and arrow-key selection with styled row buttons')

    Invoke-Control 'container.rename'
    Set-Input 'container.name' ' '
    Invoke-Control 'container.save'
    Wait-Status '1～40'
    Wait-Config ([regex]::Escape($name))
    $null = Control 'container.name'
    Set-Input 'container.name' $name
    Invoke-Control 'container.save'
    $checks.Add('invalid rename retains dialog and saved name')

    Assert-SettingsRowClick
    $checks.Add('expanded settings row opens from actual clicks at the left, center, and right')
    Assert-SettingsHover $true
    Invoke-Control 'nav.toggle'
    Capture 'collapsed'
    Assert-ButtonIcons 'collapsed'
    Assert-CompactNavigation
    Assert-UnifiedToolbar
    Assert-NavigationActions
    Assert-SettingsRowClick
    $checks.Add('compact settings row opens from actual clicks at the left, center, and right')
    $checks.Add('compact row numbers, status, and actions share the center of the navigation rail')
    if (Find-Control 'launch.default') { throw 'Compact navigation must use the single-launch popup.' }
    $null = Control 'launch.options'
    Invoke-Control 'nav.toggle'
    $checks.Add('compact navigation retains launch, settings, and stable session labels')

    Invoke-Control 'launch.options'
    Assert-ControlHeight @('launch.count','launch.once')
    Capture 'menu-launch'
    Set-Input 'launch.count' '7'
    Invoke-Control 'launch.options'
    Wait-Config 'launch_count = 2'
    $checks.Add('one-off launch draft does not change saved default')

    Invoke-Control 'settings.open'
    if ((Find-Control 'navigation') -or (Find-Control 'settings.hide-titlebar')) { throw 'Settings must be one page without sidebar or titlebar toggle.' }
    Assert-SettingsLayout
    Assert-UnifiedToolbar
    Capture 'settings-design'
    $checks.Add('settings fields share aligned 240 DIP columns and 40 DIP controls with 8 DIP action gaps')
    Set-Input 'settings.count' '2.5'
    Invoke-Control 'settings.save'
    Wait-Status '启动数量必须'
    Wait-Config 'launch_count = 2'
    Set-Input 'settings.count' '3'
    Select-Combo 'settings.path-mode' '指定路径'
    Assert-ControlHeight @('settings.path','settings.browse')
    Capture 'settings-manual'
    Set-Input 'settings.path' (Join-Path $runPath 'missing/Weixin.exe')
    Invoke-Control 'settings.save'
    Wait-Status '请选择存在'
    if (-not (Control 'settings.path').Current.HasKeyboardFocus) { throw 'Invalid path did not receive keyboard focus.' }
    Wait-Config 'launch_count = 2'
    Select-Combo 'settings.path-mode' '自动发现'
    $checks.Add('NumberBox rejects fractions and invalid paths preserve saved configuration')

    Select-Theme '浅色'
    Invoke-Control 'settings.save'
    Wait-Config 'launch_count = 3'
    Wait-Config 'theme = "light"'
    $null = Control 'settings.count'
    Capture 'settings-light'
    Assert-SettingsPalette 'settings-light' $false
    $checks.Add('settings save stays on settings and persists preferences')

    Set-Input 'settings.count' '4'
    $configFile = Get-Item -LiteralPath $configPath
    $configFile.IsReadOnly = $true
    try {
        Invoke-Control 'settings.save'
        Wait-Status '文件操作失败'
        Assert-FloatingNotice
        Capture 'notification-error'
        Assert-ButtonIcons 'notification-error'
        Start-Sleep -Milliseconds 2100
        Wait-Status '文件操作失败'
        Wait-Config 'launch_count = 3'
        if (Find-Control 'settings.error') {throw 'Settings error was duplicated above the form.'}
        if (-not (Control 'settings.save').Current.IsEnabled) { throw 'Failed save lost the editable draft.' }
    } finally { $configFile.IsReadOnly = $false }
    if ((Control 'settings.cancel').Current.Name -ne '撤销修改') { throw 'Settings restore action has an unclear accessible name.' }
    Invoke-Control 'settings.cancel'
    $countEdit = (Control 'settings.count').FindFirst([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit))
    if (-not $countEdit -or $countEdit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value -ne '3') {
        throw 'Restoring saved settings did not restore the launch count.'
    }
    $checks.Add('failed configuration writes retain saved data and editable settings draft')

    Set-Input 'settings.count' '8'
    Select-Theme '深色'
    Invoke-Control 'settings.back'
    $null = Control 'draft.save-leave'
    Invoke-Control 'draft.discard'
    $null = Control 'settings.open'
    Wait-Config 'launch_count = 3'
    Wait-Config 'theme = "light"'
    $checks.Add('unsaved return offers discard and restores the saved theme')
    Capture 'workbench-light'
    Assert-ButtonIcons 'workbench-light'
    Assert-ButtonPalette $false
    Assert-SettingsHover $false
    Assert-WorkbenchHover 'light'
    $checks.Add('settings retains side margins and both themes keep hover stable across 80 consecutive frames')

    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '8'
    Invoke-Control 'settings.cancel'
    Wait-Config 'launch_count = 3'
    Select-Theme '深色'
    Invoke-Control 'settings.save'
    Wait-Config 'theme = "dark"'
    Capture 'settings-dark'
    Assert-SettingsPalette 'settings-dark' $true
    $checks.Add('light and dark settings render the intended background, sidebar, and grouped surfaces')
    Invoke-Control 'settings.back'
    $checks.Add('cancel resets draft in place and dark theme saves')
    Assert-ButtonPalette $true
    Assert-WorkbenchHover 'dark'
    $checks.Add('both themes use readable lavender primary buttons, neutral selected rows and matching secondary hover surfaces with keyboard focus')

    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '4'
    Invoke-Control 'settings.back'
    Invoke-Control 'draft.save-leave'
    Wait-Config 'launch_count = 4'
    $null = Control 'settings.open'
    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '3'
    Invoke-Control 'settings.save'
    Wait-Config 'launch_count = 3'
    Invoke-Control 'settings.back'
    $checks.Add('save-and-return persists the shared draft and exits settings')

    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $launchProbePath
    Invoke-Control 'settings.save'
    Wait-Config 'Weixin.exe'
    Invoke-Control 'settings.back'
    Invoke-Control 'launch.default'
    Wait-Status '已提交 3 个启动请求'
    $null = Wait-Until { @(Get-ChildItem -LiteralPath $runPath -Filter 'launch-start-*.txt').Count -eq 3 } 'The isolated Weixin launch fixture did not record three starts.'
    Start-Sleep -Milliseconds 2300
    Assert-FloatingNotice
    if ((Control 'notice.action').Current.Name -ne '查看可连接窗口') { throw 'Launch notification has no accessible picker action name.' }
    Capture 'notification-launch-persistent'
    Assert-ButtonIcons 'notification-launch-persistent'
    Assert-Hover @('notice.dismiss','notice.action') 'launch-notice'
    Click-Control 'notice.action'
    $null = Wait-Until { (Find-Control 'picker.back') -and -not (Find-Control 'status') } 'Launch notification action did not open the picker and clear the notice.'
    Invoke-Control 'picker.back'
    Invoke-Control 'launch.default'
    Wait-Status '已提交 3 个启动请求'
    $null = Wait-Until { @(Get-ChildItem -LiteralPath $runPath -Filter 'launch-start-*.txt').Count -eq 6 } 'The isolated Weixin launch fixture did not record the repeated start.'
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '自动发现'
    Invoke-Control 'settings.save'
    Wait-Status '设置已保存'
    if (Find-Control 'notice.action') { throw 'An ordinary success notice retained the stale launch action.' }
    Invoke-Control 'settings.back'
    $checks.Add('launch notice persists beyond two seconds, opens the picker, and loses its stale action when replaced by ordinary success feedback')

    $longName = '测试' * 20
    Invoke-Control 'container.rename'
    Set-Input 'container.name' $longName
    Invoke-Control 'container.save'
    Wait-Config ([regex]::Escape($longName))
    if (-not [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle, [IntPtr]::Zero, 0, 0, 960, 640, 0x16)) { throw 'Could not resize the test window.' }
    Capture 'minimum-long-name'
    Assert-ButtonIcons 'minimum-long-name'
    Assert-CompactNavigation
    Assert-NavigationActions
    Invoke-Control 'settings.open'
    Assert-SettingsLayout
    Capture 'settings-minimum'
    Invoke-Control 'settings.back'
    $bounds = $script:window.Current.BoundingRectangle
    foreach ($id in @('nav.toggle','settings.open','container.add','container.rename','picker.open')) {
        $control = Control $id
        $rect = $control.Current.BoundingRectangle
        if ($control.Current.IsOffscreen -or $rect.Width -le 0 -or $rect.Height -le 0 -or
            $rect.Right -gt $bounds.Right -or $rect.Bottom -gt $bounds.Bottom) { throw "Control is clipped at minimum size: $id" }
    }
    Invoke-Control 'container.rename'
    Set-Input 'container.name' $name
    Invoke-Control 'container.save'
    Wait-Config ([regex]::Escape($name))
    $checks.Add('long Chinese names and essential controls fit minimum window')
    # Widen before the manual folding check; narrower windows automatically use compact navigation.
    $null = [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle,[IntPtr]::Zero,0,0,1200,760,0x16)
    $dpi = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle)

    # Only our renamed probe is allowed by the configured path; never bind a real WeChat window.
    $first = Start-Probe
    $second = Start-Probe
    $longTitle = '自动化微信窗口标题换行适配' * 6
    if (-not [WxManagerUiTest]::SetTitle($first.Hwnd,$longTitle)) { throw 'Could not set the controlled probe long title.' }
    Invoke-Control 'settings.open'
    Select-Combo 'settings.path-mode' '指定路径'
    Set-Input 'settings.path' $probeExecutablePath
    Invoke-Control 'settings.save'
    Wait-Config 'Weixin.exe'
    Invoke-Control 'settings.back'
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate the test application for focus checks.'
    Invoke-Control 'desktop.refresh'
    $null = Wait-Until { (Control 'desktop.count').Current.Name -eq '2 个' } 'Desktop count does not reflect the two controlled candidates.'
    foreach ($probe in @($first,$second)) {
        if ((Control "desktop.connect.$($probe.Process.Id)").Current.Name -notmatch "PID $($probe.Process.Id)(\D|$)") { throw 'Desktop card lost its process identity.' }
    }
    $longCard = Control "desktop.connect.$($first.Process.Id)"
    if (-not $longCard.Current.Name.Contains($longTitle) -or
        $longCard.Current.BoundingRectangle.Height -le 72 * ([WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0)) {
        throw 'Long Chinese candidate title was clipped instead of growing its row.'
    }
    Capture 'desktop-candidates'
    Assert-Hover @("desktop.connect.$($first.Process.Id)","desktop.connect.$($second.Process.Id)") 'candidates'
    foreach ($probe in @($first,$second)) {
        $row = Control "desktop.connect.$($probe.Process.Id)"
        $rowBounds = $row.Current.BoundingRectangle
        $texts = $row.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.PropertyCondition]::new(
                [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text))
        $titleBounds = $texts[0].Current.BoundingRectangle
        $pidBounds = $texts[1].Current.BoundingRectangle
        $actionBounds = $texts[2].Current.BoundingRectangle
        $textCenter = ($titleBounds.Top+$pidBounds.Bottom)/2
        if ([Math]::Abs($textCenter-($rowBounds.Top+$rowBounds.Bottom)/2) -gt $dpi/96.0 -or
            [Math]::Abs($textCenter-($actionBounds.Top+$actionBounds.Bottom)/2) -gt $dpi/96.0) {
            throw 'Candidate title and PID group and embed action must share the row vertical center.'
        }
    }
    $shortCard = Control "desktop.connect.$($second.Process.Id)"
    $textCondition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Text)
    $longText = $longCard.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$textCondition).Current.BoundingRectangle
    $shortText = $shortCard.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$textCondition).Current.BoundingRectangle
    $longBounds = $longCard.Current.BoundingRectangle
    $shortBounds = $shortCard.Current.BoundingRectangle
    $firstRow = if ($longBounds.Top -lt $shortBounds.Top) { $longBounds } else { $shortBounds }
    $secondRow = if ($longBounds.Top -lt $shortBounds.Top) { $shortBounds } else { $longBounds }
    $form = (Control 'content.form').Current.BoundingRectangle
    $pageTitle = (Control 'workspace.title').Current.BoundingRectangle
    if ([Math]::Abs($longBounds.Left-$shortBounds.Left) -gt $dpi/96.0 -or
        [Math]::Abs($longBounds.Right-$shortBounds.Right) -gt $dpi/96.0 -or
        [Math]::Abs($secondRow.Top-$firstRow.Bottom-8*$dpi/96.0) -gt $dpi/96.0 -or
        [Math]::Abs($longText.Left-$shortText.Left) -gt $dpi/96.0 -or
        [Math]::Abs($longBounds.Left-$form.Left) -gt $dpi/96.0 -or
        [Math]::Abs($form.Left-$pageTitle.Left) -gt $dpi/96.0) {
        throw 'Candidate rows must share the page grid, text start line and 8 DIP row spacing.'
    }
    $checks.Add('desktop candidates use full-width rows on the page grid, retain PID and grow for long Chinese titles')
    Invoke-Control "desktop.connect.$($first.Process.Id)"
    $null = Wait-Until { [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle,$first.Hwnd) } 'Desktop card did not bind its captured target.'
    Wait-Status '已连接'
    Assert-FloatingNotice
    Capture 'notification-embedded'
    Assert-ButtonIcons 'notification-embedded'
    $null = Wait-Until { (Probe-Edit $first).Current.HasKeyboardFocus } 'Notification stole embedded keyboard focus.'
    Click-Control 'notice.dismiss'
    $null = Wait-Until { -not (Find-Control 'status') -and (Probe-Edit $first).Current.HasKeyboardFocus } 'Closing the floating notification did not return embedded focus.'
    $checks.Add('floating notification stays above native content and actual close clicks restore embedded focus')
    $null = Wait-Until { (Control 'workspace.connection').Current.Name -eq '已嵌入' -and (Control 'workspace.summary').Current.Name -eq '已嵌入 1 / 2' } 'Toolbar connection summary is stale.'
    Assert-ControlHeight @('window.pin','window.detach') 32
    Assert-Hover @('window.pin','window.detach') 'attached-toolbar'
    $checks.Add('desktop rows show real PID and count and quick embed updates the current state and sidebar summary')
    $pinBounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    Invoke-Control 'window.pin'
    $null = Wait-Until { ([WxManagerUiTest]::GetWindowLongPtr($script:process.MainWindowHandle,-20).ToInt64() -band 8) -ne 0 } 'Pin did not apply native WS_EX_TOPMOST.'
    Assert-Hover @('window.pin') 'pinned-toolbar'
    Invoke-Control 'window.detach'
    Wait-Status '已返回桌面'
    Assert-Restored $first
    if ((Control 'window.pin').Current.Name -ne '取消置顶') { throw 'Pinned manager lost its unpin action after detaching.' }
    Invoke-Control 'window.pin'
    $null = Wait-Until { ([WxManagerUiTest]::GetWindowLongPtr($script:process.MainWindowHandle,-20).ToInt64() -band 8) -eq 0 } 'Unpin did not clear native WS_EX_TOPMOST.'
    $afterPin = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    foreach ($edge in @('Left','Top','Right','Bottom')) { if ($afterPin.$edge -ne $pinBounds.$edge) { throw 'Pin moved or resized the manager.' } }
    $checks.Add('toolbar pin and unpin preserve geometry and direct restore returns the native window to its original desktop placement')
    Bind-Probe $first
    $checks.Add('native viewport fills the unframed workspace beside navigation and below the toolbar without moving on success feedback')
    Assert-ContainerRow 2 '已嵌入'
    $edit = Probe-Edit $first
    $null = Wait-Until { (Probe-Edit $first).Current.HasKeyboardFocus } 'Binding did not focus the controlled edit.'
    [WxManagerUiTest]::VerifyEdit([IntPtr]::new([long]$edit.Current.NativeWindowHandle), '跨进程 UI 回归：中文 123')
    $checks.Add('PID-based window picker binds controlled process and transfers edit focus')
    [WxManagerUiTest]::ClickProbeButton($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    $null = Wait-Until { [WxManagerUiTest]::GetWindowLongPtr($first.Hwnd, -21).ToInt64() -eq 1 } 'Native button did not receive an actual mouse click after list binding.'
    $checks.Add('native button receives actual mouse clicks across periodic updates after list binding')
    [WxManagerUiTest]::VerifyTitlebarCrop($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    [WxManagerUiTest]::DragCroppedContent($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    [WxManagerUiTest]::VerifyEmbeddedGestures($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    $checks.Add('cropped title controls cannot receive pointer input and exposed content ignores title dragging')

    Assert-ControlHeight @('container.rename','container.remove') 32
    Assert-ControlHeight @('window.detach') 32
    Invoke-Control 'container.rename'
    $null = Control 'container.name'
    Capture 'dialog-rename'
    if ([WxManagerUiTest]::IsWindowVisible($first.Hwnd)) { throw 'Native content covers the rename dialog.' }
    Close-Dialog
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($first.Hwnd) -and (Probe-Edit $first).Current.HasKeyboardFocus } 'Closing rename did not restore focus.'
    Invoke-Control 'container.remove'
    $null = Control 'container.confirm-remove'
    Capture 'dialog-remove'
    if (-not [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle,$first.Hwnd)) { throw 'Remove restored the target before confirmation.' }
    Close-Dialog
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($first.Hwnd) } 'Canceling removal did not restore content.'
    $checks.Add('direct toolbar actions open dialogs; canceled removal keeps binding')

    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '4'
    Scroll-Settings $true
    $null = Control 'about.config'
    Assert-ControlHeight @('about.config','about.log')
    Capture 'settings-about'
    if (-not (Find-Control 'settings.save')) { throw 'Save action must remain available while viewing About.' }
    Scroll-Settings
    Invoke-Control 'settings.cancel'
    Wait-Config 'launch_count = 3'
    Invoke-Control 'settings.back'
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($first.Hwnd) } 'Settings did not restore content.'
    [WxManagerUiTest]::VerifyTitlebarCrop($script:process.MainWindowHandle,$script:process.Id,$first.Hwnd,$first.Process.Id)
    $checks.Add('single settings page keeps About and draft actions together; titlebar stays cropped')
    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '4'
    $null = Wait-Until { (Control 'settings.save').Current.IsEnabled } 'Draft edit did not arrive before close.'
    Click-Control 'Close'
    $null = Control 'draft.discard'
    if ($script:process.HasExited -or -not [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle,$first.Hwnd)) { throw 'Dirty close restored windows before resolving draft.' }
    Close-Dialog
    $null = Control 'settings.count'
    Invoke-Control 'settings.cancel'
    Invoke-Control 'settings.back'
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($first.Hwnd) } 'Continuing after dirty close lost native content.'
    $checks.Add('closing with a dirty draft can return to editing without restoring or losing targets')

    Select-Container 0
    $null = Wait-Until { -not [WxManagerUiTest]::IsWindowVisible($first.Hwnd) } 'Inactive target remained visible.'
    Bind-Probe $second
    Select-Container 1
    $null = Wait-Until {
        [WxManagerUiTest]::IsWindowVisible($first.Hwnd) -and
        -not [WxManagerUiTest]::IsWindowVisible($second.Hwnd) -and
        (Probe-Edit $first).Current.HasKeyboardFocus
    } 'Switching containers did not restore visibility and keyboard focus.'
    if (-not [WxManagerUiTest]::ReceivesPointer([IntPtr]::new([long](Probe-Edit $first).Current.NativeWindowHandle))) {
        throw 'The embedded native editor is occluded by another window or the XAML layer.'
    }
    Capture 'embedded'
    $checks.Add('two external processes switch visibility and keyboard focus through native UI')

    $before = [WxManagerUiTest]::Bounds($first.Hwnd)
    Invoke-Control 'nav.toggle'
    $null = Wait-Until {
        $after = [WxManagerUiTest]::Bounds($first.Hwnd)
        ($after.Right - $after.Left) -eq ($before.Right - $before.Left + 176 * $dpi / 96)
    } 'Embedded window did not resize with the collapsed sidebar.'
    Invoke-Control 'nav.toggle'
    Invoke-Control 'settings.open'
    $null = Wait-Until { -not [WxManagerUiTest]::IsWindowVisible($first.Hwnd) } 'Native target obscured the settings page.'
    Invoke-Control 'settings.back'
    $null = Wait-Until { [WxManagerUiTest]::IsWindowVisible($first.Hwnd) -and (Probe-Edit $first).Current.HasKeyboardFocus } 'Returning from settings did not restore the external window and focus.'
    $checks.Add('native carrier tracks sidebar width and settings visibility')

    $rootBounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    if (-not [WxManagerUiTest]::SetWindowPos($script:process.MainWindowHandle, [IntPtr]::Zero,
        $rootBounds.Left + 16, $rootBounds.Top + 12, 0, 0, 0x15)) { throw 'Could not move the test manager.' }
    $null = Wait-Until { [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle, $first.Hwnd) } 'Native target did not follow manager movement.'
    Click-Control 'Maximize'
    $null = Wait-Until {
        [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and
        [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle, $first.Hwnd)
    } 'Native target did not fill the maximized manager.'
    Capture 'maximized'
    Assert-ButtonIcons 'maximized'
    Click-Control 'Minimize'
    $null = Wait-Until {
        [WxManagerUiTest]::IsIconic($script:process.MainWindowHandle) -and
        -not [WxManagerUiTest]::IsWindowVisible($first.Hwnd)
    } 'Manager did not minimize and hide its native target.'
    Start-Sleep -Milliseconds 550
    $null = [WxManagerUiTest]::ShowWindowAsync($script:process.MainWindowHandle, 3)
    $null = Wait-Until { [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and (Find-Control 'Restore') } 'Manager did not return maximized after minimizing.'
    Click-Control 'Restore'
    $null = Wait-Until {
        -not [WxManagerUiTest]::IsIconic($script:process.MainWindowHandle) -and
        -not [WxManagerUiTest]::IsZoomed($script:process.MainWindowHandle) -and
        [WxManagerUiTest]::ContentFits($script:process.MainWindowHandle, $first.Hwnd) -and
        (Probe-Edit $first).Current.HasKeyboardFocus
    } 'Restoring the manager did not restore native bounds and keyboard focus.'
    if ([WxManagerUiTest]::IsWindowVisible($second.Hwnd)) { throw 'Restoring the manager exposed the inactive target.' }
    [WxManagerUiTest]::VerifyTitlebarCrop($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    $checks.Add('manager move maximize minimize and restore preserve native bounds visibility and focus')

    $popup = [WxManagerUiTest]::OpenPopup($first.Hwnd, $first.Process.Id)
    $popupProbe = [pscustomobject]@{ Hwnd = $popup }
    $null = Wait-Until {
        [WxManagerUiTest]::GetForegroundWindow() -eq $popup -and (Probe-Edit $popupProbe).Current.HasKeyboardFocus
    } 'Controlled popup did not receive keyboard focus.'
    [WxManagerUiTest]::VerifyEdit([IntPtr]::new([long](Probe-Edit $popupProbe).Current.NativeWindowHandle), '弹窗焦点保持：中文 456')
    Start-Sleep -Milliseconds 700
    if ([WxManagerUiTest]::GetForegroundWindow() -ne $popup -or -not (Probe-Edit $popupProbe).Current.HasKeyboardFocus) {
        throw 'Periodic manager updates stole focus from the controlled popup.'
    }
    if (-not [WxManagerUiTest]::PostMessageW($popup, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not close our controlled popup.' }
    $null = Wait-Until { -not [WxManagerUiTest]::OwnedWindow($popup, $first.Process.Id) } 'Controlled popup did not close.'
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { (Probe-Edit $first).Current.HasKeyboardFocus } 'Returning from the popup did not restore native keyboard focus.'
    $checks.Add('owned external popup retains independent input focus across manager ticks and returns to embedded target')

    Invoke-Control 'window.detach'
    # Reparenting precedes style and placement restoration; wait for the completed application operation.
    Wait-Status '已返回桌面'
    $null = Wait-Until { -not [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle, $first.Hwnd) } 'Detach did not release the target.'
    Assert-Restored $first
    $rootBounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    if (-not [WxManagerUiTest]::SetWindowPos($first.Hwnd, [IntPtr]::new(-1),
        $rootBounds.Left + 740, $rootBounds.Top + 340, 360, 260, 0x50)) { throw 'Could not position our controlled drop target.' }
    $null = [WxManagerUiTest]::SetForegroundWindow($first.Hwnd)
    $null = Wait-Until { [WxManagerUiTest]::GetForegroundWindow() -eq $first.Hwnd } 'Could not activate our detached probe.'
    foreach ($id in 2..5) {
        $null = Wait-Until { [WxManagerUiTest]::ProbeButtonReady($first.Hwnd,$first.Process.Id,$id) } "Detached title control $id has not finished resizing or is occluded."
        [WxManagerUiTest]::ClickProbeButton($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id, $id)
    }
    if ([WxManagerUiTest]::GetPropW($first.Hwnd, 'WxManager.TitleActions').ToInt64() -ne 4) {
        throw 'Detached title controls did not receive all four actual clicks.'
    }
    $checks.Add('detach restores all four title controls to actual mouse input')
    $null = [WxManagerUiTest]::SetForegroundWindow($script:process.MainWindowHandle)
    $null = Wait-Until { [WxManagerUiTest]::IsManagerForeground($script:process.MainWindowHandle) } 'Could not activate the manager for the pointer test.'
    Invoke-Control 'picker.open'
    Capture 'connection'
    Assert-Hover @('picker.refresh','picker.crosshair','picker.back','picker.connect') 'connection'
    $checks.Add('icon labels remain visible in shared baseline boxes across settings navigation toolbar and picker screenshots')
    Assert-ControlHeight @('picker.refresh','picker.crosshair')
    Assert-ControlHeight @('picker.back','picker.connect')
    $refresh = Layout-Bounds 'picker.refresh'
    $crosshairBounds = Layout-Bounds 'picker.crosshair'
    $back = Layout-Bounds 'picker.back'
    $connect = Layout-Bounds 'picker.connect'
    $pickerScale = [WxManagerUiTest]::GetDpiForWindow($script:process.MainWindowHandle) / 96.0
    if ([Math]::Abs($crosshairBounds.Left-$refresh.Right-8*$pickerScale) -gt $pickerScale -or
        [Math]::Abs($connect.Left-$back.Right-8*$pickerScale) -gt $pickerScale) { throw 'Picker action gaps do not use the shared 8 DIP spacing.' }
    $checks.Add('connection page uses consistent 40 DIP actions and shared 8 DIP spacing')
    $crosshair = (Control 'picker.crosshair').Current.BoundingRectangle
    [WxManagerUiTest]::DragToProbe($script:process.MainWindowHandle, $script:process.Id,
        [int]($crosshair.Left + $crosshair.Width / 2), [int]($crosshair.Top + $crosshair.Height / 2), $first.Hwnd, $first.Process.Id, $true)
    Wait-Status '选择已取消'
    if ([WxManagerUiTest]::IsHosted($script:process.MainWindowHandle, $first.Hwnd)) { throw 'Canceled crosshair drag still bound its target.' }
    $checks.Add('actual Escape cancels an active crosshair drag without binding the target')
    Invoke-Control 'picker.back'
    Start-Sleep -Milliseconds 250
    $crosshair = (Control 'picker.crosshair').Current.BoundingRectangle
    $rootBounds = [WxManagerUiTest]::Bounds($script:process.MainWindowHandle)
    if (-not [WxManagerUiTest]::SetWindowPos($first.Hwnd, [IntPtr]::new(-1),
        $rootBounds.Right-384, [int][Math]::Min($rootBounds.Bottom-200,$crosshair.Bottom+48), 360, 180, 0x50)) { throw 'Could not place the controlled target clear of the empty-state crosshair.' }
    [WxManagerUiTest]::DragToProbe($script:process.MainWindowHandle, $script:process.Id,
        [int]($crosshair.Left + $crosshair.Width / 2), [int]($crosshair.Top + $crosshair.Height / 2), $first.Hwnd, $first.Process.Id, $false)
    $null = Wait-Until { [WxManagerUiTest]::IsHosted($script:process.MainWindowHandle, $first.Hwnd) } 'Actual crosshair drag did not bind the controlled target.'
    Wait-Status '已连接'
    Dismiss-Notice
    [WxManagerUiTest]::VerifyTitlebarCrop($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    $checks.Add('empty-state crosshair pointer drag binds the controlled process and restores pointer position')
    [WxManagerUiTest]::ClickProbeButton($script:process.MainWindowHandle, $script:process.Id, $first.Hwnd, $first.Process.Id)
    $null = Wait-Until { [WxManagerUiTest]::GetWindowLongPtr($first.Hwnd, -21).ToInt64() -eq 2 } 'Native button did not receive an actual mouse click after crosshair binding.'
    $checks.Add('native button receives actual mouse clicks after crosshair capture is released')
    if (-not [WxManagerUiTest]::OwnedWindow($first.Hwnd, $first.Process.Id)) { throw 'Probe window identity changed before controlled close.' }
    if (-not [WxManagerUiTest]::PostMessageW($first.Hwnd, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not close our controlled target.' }
    $null = Wait-Until { $first.Process.HasExited } 'Controlled target did not exit.'
    Wait-Status '窗口已断开'
    $replacement = Start-Probe
    Bind-Probe $replacement
    $checks.Add('detach restores original window and exited target can be rebound through the UI')

    Invoke-Control 'settings.open'
    Set-Input 'settings.count' '4'
    $null = Wait-Until { (Control 'settings.save').Current.IsEnabled } 'Close draft was not ready.'
    Click-Control 'Close'
    Invoke-Control 'draft.discard'
    if (-not $script:process.WaitForExit(10000) -or $script:process.ExitCode -ne 0) { throw 'Discard-and-close failed.' }
    $script:process.Dispose()
    $script:process = $null
    Wait-Config 'launch_count = 3'
    Assert-Restored $second
    Assert-Restored $replacement
    $checks.Add('normal application exit restores both external processes without closing them')

    Start-App
    Wait-Config 'theme = "dark"'
    Invoke-Control 'settings.open'
    if ((Read-Config) -notmatch 'launch_count = 3') { throw 'Launch count did not survive restart.' }
    Invoke-Control 'settings.back'
    Invoke-Control 'container.remove'
    Wait-Config 'containers = \["自动化回归_工作微信"\]'
    $null = Wait-Until { (Control 'workspace.title').Current.Name -eq $name } 'Remaining container was not selected.'
    Invoke-Control 'container.remove'
    Wait-Config 'containers = \[\]'
    $checks.Add('restart persistence, remove containers and empty state')
    Stop-App

    $names = (1..50 | ForEach-Object { '"窗口 ' + $_ + '"' }) -join ','
    [IO.File]::WriteAllText($configPath,"launch_count = 3`ntheme = 'dark'`nhide_wechat_titlebar = true`ncontainers = [$names]`n",[Text.UTF8Encoding]::new($false))
    Start-App
    if ((Control 'container.add').Current.IsEnabled) { throw 'The 50-window limit is not reflected in the UI.' }
    $bounds = $script:window.Current.BoundingRectangle
    foreach ($id in @('launch.default','launch.options','settings.open','nav.toggle')) {
        $rect = (Control $id).Current.BoundingRectangle
        if ($rect.Bottom -gt $bounds.Bottom -or $rect.Height -le 0) { throw "Footer disappeared with 50 windows: $id" }
    }
    Capture 'many-windows'
    Invoke-Control 'nav.toggle'
    $scroll = (Control 'containers').GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, 100)
    $null = Wait-Until { -not (Control 'container.number.50').Current.IsOffscreen } 'Last compact row did not scroll into view.'
    Capture 'many-windows-collapsed'
    Assert-CompactNavigation
    $checks.Add('50-window navigation scrolls independently of persistent footer actions')
    Stop-App

    Move-Item -LiteralPath $configPath -Destination (Join-Path $applicationPath 'config.before-migration-test.toml')
    $previousConfigPath = Join-Path $profilePath 'wx-manager/config.toml'
    New-Item -ItemType Directory -Path (Split-Path -Parent $previousConfigPath) -Force | Out-Null
    $previousConfig = "launch_count = 4`ntheme = 'dark'`nhide_wechat_titlebar = false`ncontainers = ['迁移的工作微信','个人微信']`n"
    [IO.File]::WriteAllText($previousConfigPath,$previousConfig,[Text.UTF8Encoding]::new($false))
    Start-App
    Wait-Config 'launch_count = 4'
    Wait-Config 'hide_wechat_titlebar = false'
    Wait-Config '迁移的工作微信'
    if ([IO.File]::ReadAllText($previousConfigPath) -ne $previousConfig) { throw 'Import changed the old configuration.' }
    if (Test-Path -LiteralPath (Join-Path $runPath 'config.toml')) { throw 'Configuration followed the working directory.' }
    if (-not (Test-Path -LiteralPath (Join-Path $applicationPath 'wx-manager.log'))) { throw 'Diagnostic log is not beside the application.' }
    Invoke-Control 'settings.open'
    Scroll-Settings $true
    if ((Control 'about.config-path').Current.Name -ne $configPath) { throw 'About page reports a different config location.' }
    Invoke-Control 'settings.back'
    $checks.Add('portable config imports old preferences beside the executable and preserves the source')
    Stop-App

    [ordered]@{ passed = $true; dpi = $dpi; checks = @($checks) } |
        ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    Write-Output "PASS: $($checks.Count) UI regression scenarios; artifacts: $runPath"
} catch {
    $failure = $_.Exception.Message
    Write-Warning $_.ScriptStackTrace
    $focus = $null
    if ($script:process -and -not $script:process.HasExited) {
        try { Capture 'failure' } catch { Write-Warning $_.Exception.Message }
        try {
            $script:window.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
                ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) | $($_.Current.AutomationId) | $($_.Current.Name) | $($_.Current.BoundingRectangle)" } |
                Set-Content -LiteralPath (Join-Path $runPath 'uia.txt') -Encoding UTF8
        } catch { Write-Warning $_.Exception.Message }
        try {
            $focus = [ordered]@{
                foreground = [WxManagerUiTest]::GetForegroundWindow().ToInt64()
                manager = $script:process.MainWindowHandle.ToInt64()
                managerFocus = [WxManagerUiTest]::FocusWindow($script:process.MainWindowHandle).ToInt64()
                probes = @(foreach ($probe in $probes) {
                    if (-not $probe.Process.HasExited -and [WxManagerUiTest]::OwnedWindow($probe.Hwnd, $probe.Process.Id)) {
                        $edit = Probe-Edit $probe
                        [ordered]@{
                            pid = $probe.Process.Id
                            hwnd = $probe.Hwnd.ToInt64()
                            threadFocus = [WxManagerUiTest]::FocusWindow($probe.Hwnd).ToInt64()
                            editHwnd = $edit.Current.NativeWindowHandle
                            editFocus = $edit.Current.HasKeyboardFocus
                            editOffscreen = $edit.Current.IsOffscreen
                        }
                    }
                })
            }
        } catch { Write-Warning $_.Exception.Message }
    }
    [ordered]@{ passed = $false; error = $failure; checks = @($checks); focus = $focus } |
        ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $runPath 'report.json') -Encoding UTF8
    throw
} finally {
    if ($script:process) {
        try {
            if (-not $script:process.HasExited) {
                $null = $script:process.CloseMainWindow()
                if (-not $script:process.WaitForExit(3000)) { $script:process.Kill(); $script:process.WaitForExit() }
            }
        } finally { $script:process.Dispose() }
    }
    foreach ($probe in $probes) {
        try {
            if (-not $probe.Process.HasExited) {
                if ([WxManagerUiTest]::OwnedWindow($probe.Hwnd, $probe.Process.Id)) {
                    $null = [WxManagerUiTest]::PostMessageW($probe.Hwnd, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
                }
                if (-not $probe.Process.WaitForExit(3000)) { $probe.Process.Kill(); $probe.Process.WaitForExit() }
            }
        } finally { $probe.Process.Dispose() }
    }
}
