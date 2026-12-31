# Draws the windows opened from now on with as many pixels as the screen of the CI allows.
Add-Type @'
using System;
using System.Runtime.InteropServices;

public static class Screen {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct Mode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Device;
        public short SpecVersion, DriverVersion, Size, DriverExtra;
        public int Fields, X, Y, Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TTOption, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
        public short LogPixels;
        public int BitsPerPixel, Width, Height, Flags, Frequency;
        public int IcmMethod, IcmIntent, MediaType, DitherType, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int index, ref Mode mode);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode mode, int flags);
    [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(int action, int value, IntPtr pointer, int flags);

    public static string Enlarge() {
        var mode = new Mode { Size = (short)Marshal.SizeOf(typeof(Mode)) };
        var largest = mode;
        for (var index = 0; EnumDisplaySettingsW(null, index, ref mode); index++) {
            if (mode.Width * mode.Height > largest.Width * largest.Height) largest = mode;
        }
        return largest.Width + " x " + largest.Height + ", answer " + ChangeDisplaySettingsW(ref largest, 0);
    }
}
'@

"Screen: $([Screen]::Enlarge())"

# SPI_SETLOGICALDPIOVERRIDE: steps above the recommended scale, 4 being 200 %.
$asked = 'Add-Type -Name Dpi -Namespace Win -MemberDefinition ''[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern uint GetDpiForSystem();''; [void][Win.Dpi]::SetProcessDPIAware(); [Win.Dpi]::GetDpiForSystem()'
foreach ($steps in 4, 3, 2) {
    $accepted = [Screen]::SystemParametersInfoW(0x9F, $steps, [IntPtr]::Zero, 1)
    Start-Sleep 2
    $dpi = [int](powershell -NoProfile -Command $asked)
    "$steps steps: accepted $accepted, $dpi dots per inch"
    if ($dpi -gt 96) { exit 0 }
}
throw 'The screen kept its usual scale'
