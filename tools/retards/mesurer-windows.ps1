# Lectures separees du banc CPU. Les traces restent sur stdout.
param(
    [string] $Dossier = '.',
    [string] $VLC = "$env:ProgramFiles\VideoLAN\VLC",
    [string] $Rust = 'perf.exe',
    [string[]] $Films = @('264-1080','265-1080','264-2160','265-2160'),
    [switch] $SondeSeule
)
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$base=(Resolve-Path -LiteralPath $Dossier).Path
function Tracer-Lecture($nom,$film,$essai,$sha) {
    $hauteur=$film.Split('-')[1]
    $fichier=Join-Path $base "video\$film.mp4"
    $exe=if ($nom -eq 'Rust') { $Rust } else { 'chrono\perf-chrono.exe' }
    $p=New-Object System.Diagnostics.Process
    $p.StartInfo.FileName=Join-Path $base $exe
    $p.StartInfo.WorkingDirectory=$base
    $p.StartInfo.Arguments='"'+$fichier+'" '+$hauteur+' 1'
    $p.StartInfo.UseShellExecute=$false
    $p.StartInfo.CreateNoWindow=$true
    $p.StartInfo.RedirectStandardOutput=$true
    $p.StartInfo.RedirectStandardError=$true
    $p.StartInfo.EnvironmentVariables['PATH']="$VLC;$env:PATH"
    $p.StartInfo.EnvironmentVariables['VLC_PLUGIN_PATH']="$base\chrono\sondes;$VLC\plugins"
    $p.StartInfo.EnvironmentVariables['SILLAGE_DATES']='1'
    try {
        if (!$p.Start()) { throw "Echec $nom" }
        $stdout=$p.StandardOutput.ReadToEndAsync()
        $stderr=$p.StandardError.ReadToEnd()
        $p.WaitForExit()
        $lines=@(($stderr+"`n"+$stdout.Result) -split '[\r\n]+' | Where-Object { $_ -match '^(@[ims] |drain |fin )' })
        $frames=@($lines | Where-Object { $_ -match '^@i ' }).Count
        if ($p.ExitCode -ne 0 -or ($nom -eq 'VLC' -and !$frames)) {
            throw "Lecture $nom $film code $($p.ExitCode) images identifiees $frames"
        }
        [ordered]@{mode='video';media="$film.mp4";trial=$essai;player=$nom;sha256=$sha;lines=$lines} |
            ConvertTo-Json -Compress
    } finally { $p.Dispose() }
}
foreach ($film in $Films) {
    if ($film -notmatch '^(264|265)-(1080|2160)$') {throw 'Nom de film invalide'}
    $sha=(Get-FileHash -LiteralPath (Join-Path $base "video\$film.mp4") -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($SondeSeule) { Tracer-Lecture VLC $film 0 $sha; return }
    foreach ($essai in 1..3) {
        $ordre=if ($essai -eq 2) { 'Rust','VLC' } else { 'VLC','Rust' }
        foreach ($nom in $ordre) { Tracer-Lecture $nom $film $essai $sha }
    }
}
