$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$drives = @(Get-Disk | Where-Object BusType -eq USB | ForEach-Object {
    @{
        id = ('disk' + $_.Number)
        device_node = ('\\.\PhysicalDrive' + $_.Number)
        model = [string]$_.FriendlyName
        serial = $_.SerialNumber
        total_bytes = $_.Size
        logical_sector_size = $_.LogicalSectorSize
        is_external = $true
        is_removable = $false
        is_internal = $false
        is_system = ($_.IsBoot -or $_.IsSystem)
        is_backup = $false
        is_virtual = $false
        # Inventory alone must never authorize an erase plan.
        is_ambiguous = ($_.IsOffline -or $_.IsReadOnly -or !($_.UniqueId))
        bus_protocol = 'USB'
        connection_session = [string]$_.UniqueId
        partition_scheme = [string]$_.PartitionStyle
        volumes = @(Get-Partition -DiskNumber $_.Number | ForEach-Object {
            $partition = $_
            Get-Volume -Partition $partition -ErrorAction SilentlyContinue | ForEach-Object {
                @{
                    id = [string]$_.UniqueId
                    label = [string]$_.FileSystemLabel
                    filesystem = [string]$_.FileSystem
                    mount_point = if ($_.DriveLetter) { "$($_.DriveLetter):\" } else { $null }
                    total_bytes = $_.Size
                    free_bytes = $_.SizeRemaining
                    cluster_size_bytes = $_.AllocationUnitSize
                    # MBR removable media may have no IsHidden property value.
                    hidden = ([bool]$partition.IsHidden -or !$_.DriveLetter)
                    partition_index = $partition.PartitionNumber
                }
            }
        })
    }
})
ConvertTo-Json -InputObject $drives -Compress -Depth 6
