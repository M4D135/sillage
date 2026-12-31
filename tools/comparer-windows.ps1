# Banc en mémoire Windows. Les deux programmes livrent leurs numéros d'image sur stdout.
param(
    [string] $Dossier = '.',
    [string] $VLC = "$env:ProgramFiles\VideoLAN\VLC",
    # Un ou plusieurs programmes, par exemple 'avant\perf.exe,apres\perf.exe'.
    [string[]] $Rust = 'perf.exe',
    [string[]] $Films = @('264-1080','265-1080','264-2160','265-2160')
)
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$base=(Resolve-Path -LiteralPath $Dossier).Path
$vlcDll=Get-Item (Join-Path $VLC 'libvlc.dll')
function Mesurer-Lecture($nom,$exe,$film,$essai,$sha) {
    $hauteur=$film.Split('-')[1]
    $fichier=Join-Path $base "video\$film.mp4"
    $vitesse=if ($essai -eq 0) {32} else {1}
    $p=New-Object System.Diagnostics.Process
    $p.StartInfo.FileName=Join-Path $base $exe
    $p.StartInfo.WorkingDirectory=$base
    $p.StartInfo.Arguments='"'+$fichier+'" '+$hauteur+' '+$vitesse
    $p.StartInfo.UseShellExecute=$false
    $p.StartInfo.RedirectStandardOutput=$true
    $p.StartInfo.CreateNoWindow=$true
    $p.StartInfo.EnvironmentVariables['PATH']="$VLC;$env:PATH"
    $p.StartInfo.EnvironmentVariables['VLC_PLUGIN_PATH']=Join-Path $VLC 'plugins'
    $d=[ordered]@{trial=$essai;player=$nom;media="$film.mp4";sha256=$sha;rate=$vitesse}
    $times=@{}
    $cpu=@{}
    $peak=0L
    # Charge du PC avant le lancement, en dehors du temps du lecteur.
    # Le compteur peut manquer sur certaines editions de Windows.
    try {
        $charge = Get-CimInstance -ClassName Win32_Processor -Property LoadPercentage -ErrorAction Stop |
            Measure-Object -Property LoadPercentage -Average
        if ($charge.Count -gt 0) { $d.load_start_pct = $charge.Average }
    } catch { $d.load_start_pct = $null }
    $clock=[Diagnostics.Stopwatch]::StartNew()
    try {
        if (!$p.Start()) { throw "Echec $nom" }
        $null=$p.Handle
        while ($null -ne ($line=$p.StandardOutput.ReadLine())) {
            if ($line -match '^(1|10|185|200) (\d+)$') {
                $n=$Matches[1]
                if ($n -in '10','185') { $cpu[$n]=$p.TotalProcessorTime.TotalSeconds }
                $times[$n]=[long]$Matches[2]
                if ($n -eq '185') {
                    $p.Refresh()
                    $peak=$p.PeakWorkingSet64
                }
            } elseif ($line -match '^drain (\d+) (\d+)$') {
                $d.frames_at_end=[int]$Matches[1]
                $d.frames_after_wait=[int]$Matches[2]
            } elseif ($line -match '^retards (\d+) (\d+)$') {
                $d.late_frames=[int]$Matches[1]
                $d.max_late_us=[long]$Matches[2]
            } elseif ($line -match '^fin (\d+) (\d+) (\d+)$') {
                $d.frames=[int]$Matches[1]
                $d.unlocked=[int]$Matches[2]
                $d.internal=[int]$Matches[3]
            }
        }
        $p.WaitForExit()
        $clock.Stop()
        if ($p.ExitCode -ne 0 -or !$d.frames) {throw "Lecture $nom $film interrompue, code $($p.ExitCode)"}
        $d.wall_s=$clock.Elapsed.TotalSeconds
        $d.user_s=$p.UserProcessorTime.TotalSeconds
        $d.sys_s=$p.PrivilegedProcessorTime.TotalSeconds
        $d.first_us=$times['1']
        if ($essai -gt 0) {
            if (!$cpu.ContainsKey('185') -or !$cpu.ContainsKey('10') -or $times['185'] -le $times['10']) {
                throw "Lecture incomplete $nom $film, $($d.frames) images"
            }
            $d.peak_working_set_bytes_185=$peak
            $d.cpu_10_185_s=$cpu['185']-$cpu['10']
            $d.fps_10_185=175000000.0/($times['185']-$times['10'])
        }
        $d.vlc_version=$vlcDll.VersionInfo.ProductVersion
        $d | ConvertTo-Json -Compress
    } finally { $p.Dispose() }
}
# Une version rangée dans un dossier en porte le nom.
$lecteurs=@(foreach ($programme in $Rust -split ',') {
    $version=[IO.Path]::GetFileName([IO.Path]::GetDirectoryName($programme))
    [pscustomobject]@{nom="Sillage $version".Trim();exe=$programme}
})
$lecteurs+=[pscustomobject]@{nom='libVLC';exe='perf-vlc.exe'}
foreach ($film in $Films -split ',') {
    if ($film -notmatch '^(264|265)-(1080|2160)$') {throw 'Nom de film invalide'}
    $sha=(Get-FileHash -LiteralPath (Join-Path $base "video\$film.mp4") -Algorithm SHA256).Hash.ToLowerInvariant()
    foreach ($essai in 0..3) {
        # Chaque lecteur passe à son tour en premier. À deux, ils alternent.
        foreach ($rang in 0..($lecteurs.Count-1)) {
            $lecteur=$lecteurs[($rang+$essai)%$lecteurs.Count]
            Mesurer-Lecture $lecteur.nom $lecteur.exe $film $essai $sha
        }
    }
}
