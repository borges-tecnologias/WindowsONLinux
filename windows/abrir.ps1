# Abre um programa uma vez so: depois de cada pedido de administrador, o FreeRDP repete o comando da conexao.
try { New-Item "$env:TEMP\janela-CODIGO" -ErrorAction Stop | Out-Null } catch { exit }
$i = New-Object Diagnostics.ProcessStartInfo 'PROGRAMA', 'ARGUMENTOS'
$i.Verb = 'VERBO'
try { [void][Diagnostics.Process]::Start($i) }
catch {
    $erro = $_.Exception.GetBaseException()
    if ($erro.NativeErrorCode -eq 1223) { exit } # a pessoa recusou o pedido
    Add-Type -AssemblyName System.Windows.Forms
    [void][Windows.Forms.MessageBox]::Show($erro.Message, 'Windows')
}
