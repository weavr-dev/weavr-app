# Types into the app's window with real key presses (SendInput, scan codes of the window's own
# layout). Stops as soon as another window is in front, so nothing reaches somebody else's window.
param([int]$ProcessId, [string]$StepsFile, [switch]$Info)
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public class Keys {
  [StructLayout(LayoutKind.Sequential)] struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct IN { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KI k; [FieldOffset(8)] public MI m; }
  [DllImport("user32.dll", SetLastError=true)] static extern uint SendInput(uint n, IN[] i, int size);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern short VkKeyScanEx(char c, IntPtr hkl);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyEx(uint c, uint t, IntPtr hkl);
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LI i);
  [StructLayout(LayoutKind.Sequential)] struct LI { public uint size, tick; }
  public static uint IdleMs() { var l = new LI(); l.size = 8; GetLastInputInfo(ref l); return (uint)Environment.TickCount - l.tick; }
  public static IntPtr Win;
  public static string Layout() { uint p; return ((long)GetKeyboardLayout(GetWindowThreadProcessId(Win, out p)) & 0xffffffff).ToString("X8"); }
  public static bool Front() { if (GetForegroundWindow() != Win) { SetForegroundWindow(Win); Thread.Sleep(300); } return GetForegroundWindow() == Win; }
  [StructLayout(LayoutKind.Sequential)] struct P { public int x, y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  // Windows lets no background program take the focus, so: lift our own window, make sure that
  // the point belongs to it, and click it as a person would.
  public static void Raise() {
    if (Front()) return;
    SetWindowPos(Win, (IntPtr)(-1), 0, 0, 0, 0, 0x13); Thread.Sleep(200);
    R r; GetWindowRect(Win, out r); var p = new P { x = (r.l + r.r) / 2, y = (r.t + r.b) / 2 };
    if (GetAncestor(WindowFromPoint(p), 2) == Win) {
      SetCursorPos(p.x, p.y); var i = new IN[1]; i[0].type = 0;
      i[0].m.flags = 2; SendInput(1, i, Marshal.SizeOf(typeof(IN))); i[0].m.flags = 4; SendInput(1, i, Marshal.SizeOf(typeof(IN)));
      Thread.Sleep(300);
    }
    SetWindowPos(Win, (IntPtr)(-2), 0, 0, 0, 0, 0x13);
  }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  // The largest visible window: Process.MainWindowHandle may name a helper window of the toolkit.
  public static IntPtr Find(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); R r;
      if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r)) { long a = (long)(r.r-r.l)*(r.b-r.t); if (a > area) { area = a; best = h; } } return true; }, IntPtr.Zero);
    return best; }
  static void Guard() { if (GetForegroundWindow() != Win) throw new Exception("another window is in front"); }
  static void One(uint vk, bool up, IntPtr hkl) {
    uint sc = MapVirtualKeyEx(vk, 4, hkl); uint f = 8u | (up ? 2u : 0u);
    if ((sc & 0xff00) == 0xe000 || vk == 0xA5 || (vk >= 0x21 && vk <= 0x2E)) f |= 1;
    var i = new IN[1]; i[0].type = 1; i[0].k.scan = (ushort)(sc & 0xff); i[0].k.flags = f;
    SendInput(1, i, Marshal.SizeOf(typeof(IN)));
  }
  // mods: 1 shift, 2 ctrl, 4 alt, 8 altgr
  public static void Vk(uint vk, int mods) {
    uint p; var hkl = GetKeyboardLayout(GetWindowThreadProcessId(Win, out p));
    uint[] m = { 0xA0, 0xA2, 0xA4, 0xA5 };
    Guard();
    for (int b = 0; b < 4; b++) if ((mods & (1 << b)) != 0) One(m[b], false, hkl);
    One(vk, false, hkl); One(vk, true, hkl);
    for (int b = 3; b >= 0; b--) if ((mods & (1 << b)) != 0) One(m[b], true, hkl);
    Thread.Sleep(12);
  }
  public static void Type(string s) {
    uint p; var hkl = GetKeyboardLayout(GetWindowThreadProcessId(Win, out p));
    foreach (char c in s) {
      short r = VkKeyScanEx(c, hkl); if (r == -1) throw new Exception("no key for " + c);
      int st = (r >> 8) & 7; int mods = (st & 6) == 6 ? 8 | (st & 1) : (st & 1) | (st & 2) | (st & 4);
      Vk((uint)(r & 0xff), mods);
    }
  }
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f);
  [StructLayout(LayoutKind.Sequential)] struct R { public int l,t,r,b; }
  static void M(uint flags, int data) { Guard(); var i = new IN[1]; i[0].type = 0; i[0].m.flags = flags; i[0].m.data = (uint)data; SendInput(1, i, Marshal.SizeOf(typeof(IN))); Thread.Sleep(30); }
  static void At(int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); R r; GetWindowRect(Win, out r); Guard(); SetCursorPos(r.l + x, r.t + y); Thread.Sleep(30); }
  public static void Click(int x, int y) { At(x, y); M(2, 0); M(4, 0); }
  public static void RightClick(int x, int y) { At(x, y); M(8, 0); M(16, 0); }
  // With Ctrl held: moves there, and clicks if asked to.
  public static void Ctrl(int x, int y, bool click) {
    uint p; var hkl = GetKeyboardLayout(GetWindowThreadProcessId(Win, out p));
    At(x - 3, y); One(0xA2, false, hkl); Thread.Sleep(60);
    try { At(x, y); M(1, 0); Thread.Sleep(200); if (click) { M(2, 0); M(4, 0); } else Thread.Sleep(1500); }
    finally { One(0xA2, true, hkl); }
  }
  public static void Drag(int x, int y, int x2, int y2) { At(x, y); M(2, 0); At((x+x2)/2, (y+y2)/2); M(1, 0); At(x2, y2); M(1, 0); M(4, 0); }
  public static void Wheel(int x, int y, int notches) { At(x, y); for (int n = 0; n < Math.Abs(notches); n++) M(0x800, 120 * Math.Sign(notches)); }
  public static void Size(int w, int g) { SetWindowPos(Win, IntPtr.Zero, 0, 0, w, g, 0x16); }
}
'@
[Keys]::Win = [Keys]::Find($ProcessId)
"idle_ms=$([Keys]::IdleMs()) layout=$([Keys]::Layout()) front=$([Keys]::GetForegroundWindow() -eq [Keys]::Win)"
if ($Info) { return }
[Keys]::Raise(); if (-not [Keys]::Front()) { throw 'the window is not in front; nothing was typed' }
foreach ($line in Get-Content $StepsFile -Encoding utf8) {
  $verb, $rest = $line -split ' ', 2
  switch ($verb) {
    'type' { [Keys]::Type($rest) }
    'vk' { $n = $rest -split ' '; [Keys]::Vk([Convert]::ToUInt32($n[0], 16), [int]$n[1]) }
    'wait' { Start-Sleep -Milliseconds ([int]$rest) }
    'click' { $n = $rest -split ' '; [Keys]::Click($n[0], $n[1]) }
    'rclick' { $n = $rest -split ' '; [Keys]::RightClick($n[0], $n[1]) }
    'ctrlclick' { $n = $rest -split ' '; [Keys]::Ctrl($n[0], $n[1], $true) }
    'ctrlover' { $n = $rest -split ' '; [Keys]::Ctrl($n[0], $n[1], $false) }
    'drag' { $n = $rest -split ' '; [Keys]::Drag($n[0], $n[1], $n[2], $n[3]) }
    'wheel' { $n = $rest -split ' '; [Keys]::Wheel($n[0], $n[1], $n[2]) }
    'size' { $n = $rest -split ' '; [Keys]::Size($n[0], $n[1]) }
    default { throw "no such step: $verb" }
  }
}
'done'
