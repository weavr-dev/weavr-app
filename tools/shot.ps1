# Captures one window (by process id) to a PNG with PrintWindow(PW_RENDERFULLCONTENT).
param([int]$ProcessId, [string]$Out)
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text;
public class Shot {
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct R { public int l,t,r,b; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int size);
  // The largest visible window: Process.MainWindowHandle may name a helper window of the toolkit.
  public static IntPtr Find(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); R r;
      if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r)) { long a = (long)(r.r-r.l)*(r.b-r.t); if (a > area) { area = a; best = h; } } return true; }, IntPtr.Zero);
    return best; }
  public static string Take(IntPtr h, string file) {
    SetProcessDpiAwarenessContext((IntPtr)(-4));
    R r; GetWindowRect(h, out r); int w=r.r-r.l, g=r.b-r.t;
    using (var b = new Bitmap(w,g)) {
      bool ok; using (var gr = Graphics.FromImage(b)) { var dc = gr.GetHdc(); ok = PrintWindow(h, dc, 2); gr.ReleaseHdc(dc); }
      // Cut the invisible resize border off.
      R v; if (DwmGetWindowAttribute(h, 9, out v, 16) == 0) { var c = b.Clone(new Rectangle(v.l-r.l, v.t-r.t, v.r-v.l, v.b-v.t), b.PixelFormat); c.Save(file+".tmp", System.Drawing.Imaging.ImageFormat.Png); c.Dispose(); }
      var seen = new System.Collections.Generic.HashSet<int>();
      for (int y=0;y<g;y+=5) for (int x=0;x<w;x+=5) seen.Add(b.GetPixel(x,y).ToArgb());
      if (System.IO.File.Exists(file+".tmp")) { System.IO.File.Delete(file); System.IO.File.Move(file+".tmp", file); } else b.Save(file, System.Drawing.Imaging.ImageFormat.Png);
      return ok+" "+w+"x"+g+" dpi="+GetDpiForWindow(h)+" colours="+seen.Count;
    } } }
'@
$h = [Shot]::Find($ProcessId)
if ($h -eq 0) { throw "no window" }
[Shot]::Take($h, $Out)
