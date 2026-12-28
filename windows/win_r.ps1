# Mostra o Executar do Windows. Pelo rundll32 ele abriria com textos errados, e pelo Explorador nao abre sem a area de trabalho.
try { New-Item "$env:TEMP\janela-CODIGO" -ErrorAction Stop | Out-Null } catch { exit }
$shell = Add-Type -PassThru -Name Shell -Namespace Janela -MemberDefinition @'
[DllImport("shell32.dll", EntryPoint = "#61", CharSet = CharSet.Unicode)]
public static extern int RunFileDlg(IntPtr dono, IntPtr icone, string pasta, string titulo, string texto, int opcoes);
[DllImport("shell32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr ExtractIcon(IntPtr programa, string arquivo, int indice);
'@
# [NullString] mantem os textos do Windows; $null viraria um texto vazio.
$vazio = [NullString]::Value
$icone = $shell::ExtractIcon([IntPtr]::Zero, 'shell32.dll', 24)
[void]$shell::RunFileDlg([IntPtr]::Zero, $icone, $env:USERPROFILE, $vazio, $vazio, 0)
