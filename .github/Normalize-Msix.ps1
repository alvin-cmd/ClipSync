#requires -Version 7.4
# Normalize only DOS timestamps in an unsigned MakeAppx ZIP64 package.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'
$file = Get-Item -LiteralPath $Path
if ($file.Extension -ine '.msix' -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
    throw 'Expected a regular unsigned MSIX file.'
}
$stream = [IO.File]::Open($file.FullName, 'Open', 'ReadWrite', 'None')
try {
    $length = $stream.Length
    function Read-At([long]$Offset, [int]$Count) {
        if ($Offset -lt 0 -or $Count -lt 0 -or $Offset -gt $length - $Count) {
            throw 'ZIP header is outside the package.'
        }
        $bytes = [byte[]]::new($Count)
        $stream.Position = $Offset
        $stream.ReadExactly($bytes)
        return ,$bytes
    }
    function U16($b, [int]$i) { [BitConverter]::ToUInt16($b, $i) }
    function U32($b, [int]$i) { [BitConverter]::ToUInt32($b, $i) }
    function U64($b, [int]$i) {
        $n = [BitConverter]::ToUInt64($b, $i)
        if ($n -gt [long]::MaxValue) { throw 'ZIP64 value exceeds supported range.' }
        [long]$n
    }
    # MakeAppx emits a ZIP64 end record and locator even for small packages.
    # Reject comments, split archives, extensions and unexpected layouts.
    $end = Read-At ($length - 22) 22
    if ((U32 $end 0) -ne 0x06054b50 -or (U16 $end 20) -ne 0 -or
        (U16 $end 4) -ne 0xffff -or (U16 $end 6) -ne 0xffff -or
        (U16 $end 8) -ne 0xffff -or (U16 $end 10) -ne 0xffff -or
        (U32 $end 12) -ne [uint32]::MaxValue -or (U32 $end 16) -ne [uint32]::MaxValue) {
        throw 'Unexpected MakeAppx end record.'
    }
    $locator = Read-At ($length - 42) 20
    if ((U32 $locator 0) -ne 0x07064b50 -or (U32 $locator 4) -ne 0 -or (U32 $locator 16) -ne 1) {
        throw 'Invalid ZIP64 locator.'
    }
    $endOffset = U64 $locator 8
    if ($endOffset -ne $length - 98) { throw 'Unexpected ZIP64 end record position.' }
    $end64 = Read-At $endOffset 56
    if ((U32 $end64 0) -ne 0x06064b50 -or (U64 $end64 4) -ne 44 -or
        (U32 $end64 16) -ne 0 -or (U32 $end64 20) -ne 0) {
        throw 'Invalid ZIP64 end record.'
    }
    $count = U64 $end64 32
    $centralSize = U64 $end64 40
    $centralOffset = U64 $end64 48
    if ($count -lt 1 -or $count -gt 100000 -or (U64 $end64 24) -ne $count -or
        $centralOffset -gt $endOffset -or $centralSize -ne $endOffset - $centralOffset) {
        throw 'Invalid ZIP64 directory bounds.'
    }
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $records = [Collections.Generic.List[object]]::new()
    $patches = [Collections.Generic.List[long]]::new()
    $position = $centralOffset
    for ($i = 0L; $i -lt $count; $i++) {
        if ($position -gt $endOffset - 46) { throw 'Truncated ZIP directory.' }
        $h = Read-At $position 46
        $nameLength = U16 $h 28
        $extraLength = U16 $h 30
        $commentLength = U16 $h 32
        if ((U32 $h 0) -ne 0x02014b50 -or (U16 $h 8) -ne 8 -or
            (U16 $h 10) -notin 0,8 -or (U32 $h 20) -ne [uint32]::MaxValue -or
            (U32 $h 24) -ne [uint32]::MaxValue -or (U32 $h 42) -ne [uint32]::MaxValue -or
            (U16 $h 34) -ne 0 -or $nameLength -eq 0 -or $extraLength -ne 28 -or $commentLength -ne 0) {
            throw 'Unexpected MakeAppx central header.'
        }
        $recordSize = 46 + $nameLength + $extraLength
        if ($recordSize -gt $endOffset - $position) { throw 'Central record exceeds directory.' }
        $nameBytes = Read-At ($position + 46) $nameLength
        $name = [Text.UTF8Encoding]::new($false, $true).GetString($nameBytes)
        if ($name -match '(^/|[\\:\x00]|(^|/)\.\.?(/|$)|/$)' -or !$names.Add($name) -or
            $name -ieq 'AppxSignature.p7x' -or $name -ieq 'AppxMetadata/CodeIntegrity.cat') {
            throw 'Signed package, duplicate name or invalid ZIP entry.'
        }
        $extra = Read-At ($position + 46 + $nameLength) 28
        if ((U16 $extra 0) -ne 1 -or (U16 $extra 2) -ne 24) { throw 'Unexpected ZIP64 extra field.' }
        $records.Add([pscustomobject]@{
            Offset = U64 $extra 20
            Size = U64 $extra 12
            RawSize = U64 $extra 4
            Name = $name
            Crc = U32 $h 16
            Method = U16 $h 10
        })
        $patches.Add($position + 12)
        $position += $recordSize
    }
    if ($position -ne $endOffset -or !$names.Contains('AppxManifest.xml') -or
        !$names.Contains('AppxBlockMap.xml') -or !$names.Contains('[Content_Types].xml')) {
        throw 'Missing required package entries or invalid directory size.'
    }
    # Validate every local header and data descriptor before changing a byte.
    $position = 0L
    foreach ($r in ($records | Sort-Object Offset)) {
        if ($r.Offset -ne $position -or $position -gt $centralOffset - 30) {
            throw 'Local records overlap or are not contiguous.'
        }
        $h = Read-At $position 30
        $nameLength = U16 $h 26
        if ((U32 $h 0) -ne 0x04034b50 -or (U16 $h 6) -ne 8 -or
            (U16 $h 8) -ne $r.Method -or (U16 $h 28) -ne 0 -or
            (U32 $h 14) -ne 0 -or (U32 $h 18) -ne 0 -or (U32 $h 22) -ne 0) {
            throw 'Unexpected MakeAppx local header.'
        }
        $nameBytes = Read-At ($position + 30) $nameLength
        if ([Text.UTF8Encoding]::new($false, $true).GetString($nameBytes) -cne $r.Name) {
            throw 'Local and central names differ.'
        }
        $dataStart = $position + 30 + $nameLength
        if ($dataStart -gt $centralOffset - 24 -or $r.Size -gt $centralOffset - 24 - $dataStart) {
            throw 'Local compressed data exceeds package bounds.'
        }
        $descriptor = Read-At ($dataStart + $r.Size) 24
        if ((U32 $descriptor 0) -ne 0x08074b50 -or (U32 $descriptor 4) -ne $r.Crc -or
            (U64 $descriptor 8) -ne $r.Size -or (U64 $descriptor 16) -ne $r.RawSize) {
            throw 'Invalid ZIP64 data descriptor.'
        }
        $patches.Add($position + 10)
        $position = $dataStart + $r.Size + 24
    }
    if ($position -ne $centralOffset) { throw 'Unexpected data before the ZIP directory.' }
    # DOS time 00:00:00, date 2000-01-01. No payload, CRC or block map changes.
    $stamp = [byte[]]@(0, 0, 0x21, 0x28)
    foreach ($offset in $patches) {
        $stream.Position = $offset
        $stream.Write($stamp)
    }
    $stream.Flush($true)
} finally {
    $stream.Dispose()
}
