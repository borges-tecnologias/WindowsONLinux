# Lista os programas do Menu Iniciar e grava nome, comando e ícone na pasta deste script.
$ErrorActionPreference = 'Stop'
$saida = $PSScriptRoot
try {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class Icones {
    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr hbm); }
    [StructLayout(LayoutKind.Sequential)] struct SIZE { public int cx, cy; }
    [StructLayout(LayoutKind.Sequential)] struct BITMAP {
        public int type, width, height, widthBytes; public short planes, bits; public IntPtr dados;
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string nome, IntPtr bc, [MarshalAs(UnmanagedType.LPStruct)] Guid iid,
        [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);
    [DllImport("gdi32.dll")] static extern int GetObject(IntPtr h, int tamanho, out BITMAP b);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);
    public static void Salvar(string item, string arquivo) {
        IShellItemImageFactory f;
        SHCreateItemFromParsingName(item, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out f);
        IntPtr h;
        SIZE s; s.cx = 256; s.cy = 256;
        Marshal.ThrowExceptionForHR(f.GetImage(s, 4, out h)); // 4 = só o ícone
        try {
            BITMAP b;
            GetObject(h, Marshal.SizeOf(typeof(BITMAP)), out b);
            using (var origem = new Bitmap(b.width, b.height, b.widthBytes, PixelFormat.Format32bppPArgb, b.dados))
            using (var copia = new Bitmap(origem)) {
                copia.RotateFlip(RotateFlipType.RotateNoneFlipY); // o GDI guarda de baixo para cima
                copia.Save(arquivo, ImageFormat.Png);
            }
        } finally { DeleteObject(h); }
    }
}
'@
    $daMicrosoft = @{ 'Microsoft.WindowsNotepad_*' = 'notepad.exe'; 'Microsoft.Paint_*' = 'mspaint.exe'; 'Microsoft.OutlookForWindows_*' = 'olk.exe' }
    $lista = @()
    foreach ($item in (New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items()) {
        $id = $item.Path
        $programa = [string]$item.ExtendedProperty('System.Link.TargetParsingPath')
        $argumentos = [string]$item.ExtendedProperty('System.Link.Arguments')
        if ($programa) {
            if ($programa -notlike '*.exe' -or $programa -like "$env:windir\*") { continue }
            if ("$($item.Name) $programa" -match 'unins|desinstal') { continue }
        } elseif ($id -like '*!*') {
            $argumentos = ''
            $conhecido = $daMicrosoft.Keys | Where-Object { $id -like $_ } | Select-Object -First 1
            if ($conhecido) { $programa = $daMicrosoft[$conhecido] }
            elseif ($id -like 'Microsoft*' -or $id -like 'windows.*') { continue }
            else { $programa = 'explorer.exe'; $argumentos = "shell:AppsFolder\$id" }
        } else { continue }
        $icone = "$($lista.Count).png"
        try { [Icones]::Salvar("shell:AppsFolder\$id", "$saida\$icone") } catch { $icone = '' }
        $lista += [ordered]@{ nome = $item.Name; programa = $programa; argumentos = $argumentos; icone = $icone }
    }
    $texto = ConvertTo-Json -InputObject @($lista)
    [IO.File]::WriteAllText("$saida\lista.tmp", $texto)
    Move-Item -Force "$saida\lista.tmp" "$saida\lista.json"
} catch {
    [IO.File]::WriteAllText("$saida\erro.txt", ($_ | Out-String))
}
