#requires -Version 7.4
# Run from the checkout root. FFmpeg is a fixture generator and independent decoder only.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$oldVideo = $env:CLIPSYNC_TEST_VIDEO
$oldAudio = $env:CLIPSYNC_TEST_AUDIO
$oldOutput = $env:CLIPSYNC_TEST_OUTPUT
try {
    foreach ($fps in 30,60) {
        $folder = (New-Item -ItemType Directory -Path "target/media-$fps-$([guid]::NewGuid().ToString('N'))").FullName
        $env:CLIPSYNC_TEST_OUTPUT = $folder
        $env:CLIPSYNC_TEST_VIDEO = Join-Path $folder 'sample.mp4'
        # The middle two seconds must disappear from both tracks, including at a non-keyframe.
        ffmpeg -v error -f lavfi -i "color=blue:s=640x360:r=$($fps):d=1" `
            -f lavfi -i "color=red:s=640x360:r=$($fps):d=2" -f lavfi -i "color=green:s=640x360:r=$($fps):d=1" `
            -f lavfi -i 'sine=frequency=880:duration=2' -filter_complex `
            '[0:v][1:v][2:v]concat=n=3:v=1:a=0[v];[3:a]adelay=1000,apad=whole_dur=4[a]' `
            -map '[v]' -map '[a]' -c:v libx264 -g 240 -c:a aac $env:CLIPSYNC_TEST_VIDEO
        cargo test --release --locked --bin clipsync native_media -- --ignored --nocapture
        if ($fps -eq 60) {
            cargo test --release --locked --bin clipsync native_review_cut_and_approve -- --ignored
        }
        $files = @('sample - edit.mp4','sample - edit 2.mp4','sample - edit 3.mp4')
        if ($fps -eq 60) { $files += 'from-timeline.mp4' }
        foreach ($name in $files) {
            $file = Join-Path $folder $name
            $raw = "$file.rgb"
            # Keep the source time base so adjacent frames at the splice stay distinct.
            ffmpeg -v error -i $file -vf 'scale=1:1,format=rgb24' -fps_mode passthrough -enc_time_base demux -f rawvideo $raw
            $pixels = [IO.File]::ReadAllBytes($raw)
            $blue = $green = 0
            for ($i=0; $i -lt $pixels.Length; $i+=3) {
                if ($pixels[$i] -gt 50) { throw "Red content leaked into $file at frame $($i/3)" }
                if ($pixels[$i+1] -gt 95) { $green++ }
                if ($pixels[$i+2] -gt 160) { $blue++ }
            }
            if ($blue -lt 12 -or $green -lt 12) { throw "Missing retained scenes in $file" }
            $audio = ffprobe -v error -select_streams a -show_entries stream=codec_name -of csv=p=0 $file
            if ($name.EndsWith('2.mp4')) {
                if ($audio) { throw 'Remove audio left an audio stream.' }
            } else {
                if (!$audio) { throw 'The audio stream was lost.' }
                $pcm = "$file.pcm"
                ffmpeg -v error -i $file -vn -ac 1 -f s16le $pcm
                $samples = [IO.File]::ReadAllBytes($pcm)
                if ($samples.Length -lt 10000) { throw 'Too little audio.' }
                for ($i=0; $i -lt $samples.Length; $i+=2) {
                    if ([Math]::Abs([int][BitConverter]::ToInt16($samples,$i)) -gt 32) { throw 'Private audio remained.' }
                }
            }
            Write-Output "Checked $name at $fps fps, $blue blue frames and $green green frames."
        }
        # A quieter tone on both sides of the louder private interval distinguishes
        # a selective mute from dropping the entire soundtrack. Keep the red video.
        $env:CLIPSYNC_TEST_AUDIO = Join-Path $folder 'voice.mp4'
        $testSignal = 'aevalsrc=if(between(t\,1\,3)\,0.65*sin(2*PI*880*t)\,0.10*sin(2*PI*260*t)):s=48000:d=4'
        ffmpeg -v error -i $env:CLIPSYNC_TEST_VIDEO -f lavfi -i $testSignal -map 0:v -map 1:a `
            -c:v copy -c:a aac -ac 2 $env:CLIPSYNC_TEST_AUDIO
        cargo test --release --locked --bin clipsync native_audio_track -- --ignored --nocapture
        $partial = @('voice - edit.mp4','voice - edit 3.mp4')
        if ($fps -eq 60) {
            cargo test --release --locked --bin clipsync native_audio_timeline -- --ignored --nocapture
            cargo test --release --locked --bin clipsync native_trim_handles -- --ignored --nocapture
            $partial += 'from-audio-ui.mp4'
        }
        $silent = Join-Path $folder 'voice - edit 2.mp4'
        if (ffprobe -v error -select_streams a -show_entries stream=codec_name -of csv=p=0 $silent) {
            throw 'Full-track mute left an audio stream.'
        }
        foreach ($name in $partial) {
            $file = Join-Path $folder $name
            $raw = "$file.rgb"
            ffmpeg -v error -i $file -vf 'scale=1:1,format=rgb24' -fps_mode passthrough -enc_time_base demux -f rawvideo $raw
            $pixels = [IO.File]::ReadAllBytes($raw)
            $red = 0
            for ($i=0; $i -lt $pixels.Length; $i+=3) {
                if ($pixels[$i] -gt 180) { $red++ }
            }
            if ($red -lt (2*$fps - 3) -or $pixels.Length/3 -lt (4*$fps - 4)) { throw "Muted video lost footage in $name." }
            $pcm = "$file.pcm"
            ffmpeg -v error -i $file -vn -ac 1 -ar 16000 -f s16le $pcm
            $samples = [IO.File]::ReadAllBytes($pcm)
            if ($samples.Length -lt 124800) { throw 'Audio timeline was shortened.' }
            $before = $inside = $after = 0
            for ($i=0; $i -lt $samples.Length; $i+=2) {
                $amp = [Math]::Abs([int][BitConverter]::ToInt16($samples,$i))
                if ($i -lt 32000) { $before = [Math]::Max($before,$amp) }
                elseif ($i -lt 96000) { $inside = [Math]::Max($inside,$amp) }
                else { $after = [Math]::Max($after,$amp) }
            }
            if ($inside -gt 32 -or $before -lt 500 -or $after -lt 500 -or $before -gt 5000 -or $after -gt 5000) {
                throw "Unexpected audio levels in $name ($before, $inside, $after)."
            }
            Write-Output "Checked $name at $fps fps, $red red frames retained, peak levels $before, $inside, $after."
        }
    }
} finally {
    $env:CLIPSYNC_TEST_VIDEO = $oldVideo
    $env:CLIPSYNC_TEST_AUDIO = $oldAudio
    $env:CLIPSYNC_TEST_OUTPUT = $oldOutput
}
