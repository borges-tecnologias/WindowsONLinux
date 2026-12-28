# Fecha os programas como o X da janela, para que perguntem se devem salvar, e so entao desliga.
# O shutdown.exe sozinho espera calado por um programa aberto, ou com /f perde o que nao foi salvo.
$eu = (Get-Process -Id $PID).SessionId
$live = Get-Process explorer -ErrorAction SilentlyContinue | Where-Object SessionId -ne $eu |
    Select-Object -ExpandProperty SessionId -Unique
if ($live -and -not $FECHAR_LIVE) { exit }
# Janelas do proprio Windows, sem nada a salvar; algumas nem aparecem e nunca fecham.
$sistema = 'rdpinit', 'rdpshell', 'TextInputHost', 'SystemSettings', 'ApplicationFrameHost'
$pedidos = @{}
# Um minuto: quem cancelou e voltou a trabalhar nao pode ser surpreendido depois.
foreach ($i in 1..120) {
    # Sem Path, o programa e de administrador e nao aceita o pedido: fecha junto com o Windows.
    $abertos = Get-Process | Where-Object {
        $_.SessionId -eq $eu -and $_.MainWindowTitle -and $_.ProcessName -notin $sistema -and $_.Path
    }
    if (-not $abertos) {
        $live | ForEach-Object { logoff.exe $_ }
        shutdown.exe $ACAO /f /t 0
        exit
    }
    foreach ($a in $abertos) {
        $janela = "$($a.MainWindowHandle)"
        # Uma vez por janela: repetir cancelaria a pergunta de salvar.
        if (-not $pedidos[$janela]) { $pedidos[$janela] = $true; [void]$a.CloseMainWindow() }
    }
    Start-Sleep -Milliseconds 500
}
