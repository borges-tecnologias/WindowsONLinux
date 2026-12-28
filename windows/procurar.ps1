# Mostra a janela "Abrir" do Windows e inicia o que for escolhido, na mesma conexao.
Add-Type -AssemblyName System.Windows.Forms
$d = New-Object Windows.Forms.OpenFileDialog
$d.Title = 'Procurar no Windows'
$d.InitialDirectory = 'C:\'
$d.DereferenceLinks = $false # o atalho pode ter argumentos
$d.Filter = 'Programas|*.exe;*.msi;*.lnk;*.bat;*.cmd|Todos os arquivos|*.*'
if ($d.ShowDialog() -eq 'OK') {
    try { [void][Diagnostics.Process]::Start($d.FileName) }
    catch { [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, 'Procurar no Windows') }
}
