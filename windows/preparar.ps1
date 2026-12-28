$ErrorActionPreference = 'Stop'

$eu = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $eu.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host 'Clique com o botão direito em preparar.cmd e escolha "Executar como administrador".'
    exit 1
}
$edicao = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').EditionID
if ($edicao -like 'Core*') {
    Write-Host 'O Windows Home não aceita conexões RDP. Use o Pro.'
    exit 1
}

function Definir($caminho, $nome, $valor) {
    if (-not (Test-Path $caminho)) { New-Item -Path $caminho -Force | Out-Null }
    New-ItemProperty -Path $caminho -Name $nome -Value $valor -PropertyType DWord -Force | Out-Null
}
$ts = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server'
Definir $ts 'fDenyTSConnections' 0
Definir "$ts\WinStations\RDP-Tcp" 'UserAuthentication' 1
Definir 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Terminal Server\TSAppAllowList' 'fDisabledAllowList' 1
Definir 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services' 'fAllowUnlistedRemotePrograms' 1
Enable-NetFirewallRule -Group '@FirewallAPI.dll,-28752'

Write-Host 'Pronto. Reinicie o Windows para concluir.'
