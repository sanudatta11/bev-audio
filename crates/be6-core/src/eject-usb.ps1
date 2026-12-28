$ErrorActionPreference = 'Stop'
$disk = Get-Disk -Number ([int]$env:BE6_NUMBER)
if ($disk.BusType -ne 'USB' -or $disk.IsBoot -or $disk.IsSystem -or !$disk.UniqueId -or $disk.UniqueId -ne $env:BE6_ID) {
    throw 'USB identity changed or protected disk'
}
$device = Get-CimInstance Win32_DiskDrive -Filter "Index=$($disk.Number)"
if (!$device.PNPDeviceID) { throw 'Cannot determine USB device instance' }
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class Removal {
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode)]
    public static extern uint CM_Locate_DevNodeW(out uint node, string id, uint flags);
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode)]
    public static extern uint CM_Request_Device_EjectW(uint node, out uint veto, System.Text.StringBuilder reason, uint length, uint flags);
}
'@
[uint32]$node = 0
[uint32]$veto = 0
$reason = New-Object System.Text.StringBuilder 512
if ([Removal]::CM_Locate_DevNodeW([ref]$node, $device.PNPDeviceID, 0)) { throw 'USB device disconnected' }
if ([Removal]::CM_Request_Device_EjectW($node, [ref]$veto, $reason, 512, 0)) { throw "Removal denied ($veto) $reason" }
