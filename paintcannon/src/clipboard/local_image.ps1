# Read registered formats as raw bytes, without deserializing clipboard objects
# or converting animated images into a single bitmap.
$ErrorActionPreference = 'Stop'
Add-Type -Namespace PaintCannon -Name Clipboard -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr owner);
[DllImport("user32.dll")] public static extern bool CloseClipboard();
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern uint RegisterClipboardFormat(string name);
[DllImport("user32.dll")] public static extern IntPtr GetClipboardData(uint format);
[DllImport("kernel32.dll")] public static extern UIntPtr GlobalSize(IntPtr handle);
[DllImport("kernel32.dll")] public static extern IntPtr GlobalLock(IntPtr handle);
[DllImport("kernel32.dll")] public static extern bool GlobalUnlock(IntPtr handle);
'@

$stdout = [Console]::OpenStandardOutput()
if (![PaintCannon.Clipboard]::OpenClipboard([IntPtr]::Zero)) { return }
try {
    foreach ($name in 'PNG','image/png','JPEG','JFIF','image/jpeg','WebP','image/webp','GIF','image/gif') {
        $format = [PaintCannon.Clipboard]::RegisterClipboardFormat($name)
        $handle = [PaintCannon.Clipboard]::GetClipboardData($format)
        if ($handle -eq [IntPtr]::Zero) { continue }
        $size = [PaintCannon.Clipboard]::GlobalSize($handle).ToUInt64()
        if ($size -eq 0 -or $size -gt 64MB) { continue }
        $ptr = [PaintCannon.Clipboard]::GlobalLock($handle)
        if ($ptr -eq [IntPtr]::Zero) { continue }
        try {
            $bytes = New-Object byte[] $size
            [Runtime.InteropServices.Marshal]::Copy($ptr, $bytes, 0, [int]$size)
        } finally {
            [void][PaintCannon.Clipboard]::GlobalUnlock($handle)
        }
        $stdout.Write($bytes, 0, $bytes.Length)
        return
    }
} finally {
    [void][PaintCannon.Clipboard]::CloseClipboard()
}

# Get-Clipboard opens the clipboard itself. Use it only for bitmap-only copies.
$image = Get-Clipboard -Format Image
if ($image) {
    $stream = New-Object System.IO.MemoryStream
    $image.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    $stream.WriteTo($stdout)
}
