using System.Buffers.Binary;
using System.Net;
using System.Text;

namespace Packetly.Core;

/// <summary>
/// Pure-C# reader for MaxMind DB v2 (.mmdb) country databases (GeoLite2 Country,
/// DB-IP Country Lite, IPInfo Country, or custom test MMDBs). Zero external
/// dependencies and thread-safe for concurrent lookups once constructed.
/// </summary>
internal sealed class MmdbReader
{
    private readonly byte[] _data;
    private readonly int _nodeCount;
    private readonly int _recordSize;
    private readonly int _nodeByteSize;
    private readonly int _searchTreeSize;
    private readonly int _dataSectionStart;
    private readonly int _ipv4StartNode;

    public int IpVersion { get; }
    public string DatabaseType { get; }
    public ulong BuildEpoch { get; }
    public int NodeCount => _nodeCount;
    public int RecordSize => _recordSize;

    // Exact 14-byte MaxMind metadata start marker: 0xAB 0xCD 0xEF "MaxMind.com"
    private static readonly byte[] MagicMarker =
    [
        0xAB, 0xCD, 0xEF,
        (byte)'M', (byte)'a', (byte)'x', (byte)'M', (byte)'i', (byte)'n', (byte)'d',
        (byte)'.', (byte)'c', (byte)'o', (byte)'m'
    ];

    private MmdbReader(byte[] data, int nodeCount, int recordSize, int ipVersion, string databaseType, ulong buildEpoch)
    {
        _data = data;
        _nodeCount = nodeCount;
        _recordSize = recordSize;
        _nodeByteSize = recordSize / 4;
        _searchTreeSize = nodeCount * _nodeByteSize;
        _dataSectionStart = _searchTreeSize + 16;
        IpVersion = ipVersion;
        DatabaseType = databaseType;
        BuildEpoch = buildEpoch;

        if (_dataSectionStart > _data.Length)
            throw new InvalidDataException("MMDB search tree exceeds file size.");

        _ipv4StartNode = ipVersion == 6 ? ComputeIpV4StartNode() : 0;
    }

    public static MmdbReader Open(string path) => FromBytes(File.ReadAllBytes(path));

    public static MmdbReader FromBytes(byte[] bytes)
    {
        ArgumentNullException.ThrowIfNull(bytes);
        int minStart = Math.Max(0, bytes.Length - 131072 - MagicMarker.Length);
        int markerPos = LastIndexOfMarker(bytes, minStart);
        if (markerPos < 0)
            throw new InvalidDataException("Invalid MMDB file: MaxMind metadata marker not found.");

        int pos = markerPos + MagicMarker.Length;
        var (metaVal, _) = DecodeValue(bytes, pos, dataBase: 0, depth: 0);
        if (metaVal is not Dictionary<string, object?> meta)
            throw new InvalidDataException("Invalid MMDB metadata object.");

        int nodeCount = GetInt(meta, "node_count");
        int recordSize = GetInt(meta, "record_size");
        int ipVersion = GetInt(meta, "ip_version");
        string dbType = meta.TryGetValue("database_type", out var dt) && dt is string s ? s : "unknown";
        ulong buildEpoch = meta.TryGetValue("build_epoch", out var be) ? ConvertToUInt64(be) : 0;

        if (nodeCount <= 0) throw new InvalidDataException("Invalid MMDB node_count.");
        if (recordSize is not (24 or 28 or 32)) throw new InvalidDataException($"Unsupported MMDB record_size {recordSize}.");
        if (ipVersion is not (4 or 6)) throw new InvalidDataException($"Unsupported MMDB ip_version {ipVersion}.");

        return new MmdbReader(bytes, nodeCount, recordSize, ipVersion, dbType, buildEpoch);
    }

    public string? LookupCountry(IPAddress ip)
    {
        if (ip.IsIPv4MappedToIPv6) ip = ip.MapToIPv4();
        var addr = ip.GetAddressBytes();
        int node;
        if (addr.Length == 4)
        {
            node = _ipv4StartNode;
        }
        else if (addr.Length == 16)
        {
            if (IpVersion == 4) return null;
            node = 0;
        }
        else
        {
            return null;
        }

        if (node < _nodeCount)
        {
            int totalBits = addr.Length * 8;
            for (int i = 0; i < totalBits; i++)
            {
                int bit = (addr[i >> 3] >> (7 - (i & 7))) & 1;
                node = ReadNode(node, bit);
                if (node >= _nodeCount) break;
            }
        }

        if (node == _nodeCount) return null;
        int offset = _searchTreeSize + (node - _nodeCount);
        if (offset < _dataSectionStart || offset >= _data.Length) return null;

        var (val, _) = DecodeValue(_data, offset, _dataSectionStart, depth: 0);
        return ExtractCountryCode(val);
    }

    private int ComputeIpV4StartNode()
    {
        int node = 0;
        for (int i = 0; i < 96 && node < _nodeCount; i++)
            node = ReadNode(node, 0);
        return node;
    }

    private int ReadNode(int nodeIdx, int bit)
    {
        int off = nodeIdx * _nodeByteSize;
        if (off + _nodeByteSize > _searchTreeSize)
            throw new InvalidDataException("MMDB search tree traversal out of bounds.");

        uint record = _recordSize switch
        {
            24 => bit == 0
                ? ((uint)_data[off] << 16) | ((uint)_data[off + 1] << 8) | _data[off + 2]
                : ((uint)_data[off + 3] << 16) | ((uint)_data[off + 4] << 8) | _data[off + 5],
            28 => bit == 0
                ? (((uint)_data[off + 3] >> 4) << 24) | ((uint)_data[off] << 16) | ((uint)_data[off + 1] << 8) | _data[off + 2]
                : (((uint)_data[off + 3] & 0x0Fu) << 24) | ((uint)_data[off + 4] << 16) | ((uint)_data[off + 5] << 8) | _data[off + 6],
            32 => bit == 0
                ? BinaryPrimitives.ReadUInt32BigEndian(_data.AsSpan(off, 4))
                : BinaryPrimitives.ReadUInt32BigEndian(_data.AsSpan(off + 4, 4)),
            _ => throw new InvalidDataException($"Unsupported record_size {_recordSize}"),
        };
        return checked((int)record);
    }

    private static string? ExtractCountryCode(object? val)
    {
        if (val is not Dictionary<string, object?> map) return null;

        if (map.TryGetValue("country", out var c))
        {
            var code = CodeFromNode(c);
            if (code != null) return code;
        }
        if (map.TryGetValue("country_code", out var cc) && cc is string direct && NormalizeIso(direct) is { } directCode)
            return directCode;
        if (map.TryGetValue("registered_country", out var rc))
        {
            var code = CodeFromNode(rc);
            if (code != null) return code;
        }
        if (map.TryGetValue("represented_country", out var rep))
        {
            var code = CodeFromNode(rep);
            if (code != null) return code;
        }
        return null;
    }

    private static string? CodeFromNode(object? node)
    {
        if (node is string direct) return NormalizeIso(direct);
        if (node is Dictionary<string, object?> dict && dict.TryGetValue("iso_code", out var iso) && iso is string s)
            return NormalizeIso(s);
        return null;
    }

    private static string? NormalizeIso(string? s)
    {
        if (string.IsNullOrWhiteSpace(s)) return null;
        var clean = s.Trim().ToUpperInvariant();
        return clean.Length is >= 2 and <= 3 ? clean : null;
    }

    private static (object? Value, int NextPos) DecodeValue(byte[] data, int pos, int dataBase, int depth)
    {
        if (depth > 24 || pos < 0 || pos >= data.Length)
            throw new InvalidDataException("Corrupt or overly nested MMDB data record.");

        byte ctrl = data[pos++];
        int type = ctrl >> 5;
        if (type == 0)
        {
            if (pos >= data.Length) throw new InvalidDataException("Truncated extended MMDB type.");
            type = 7 + data[pos++];
        }

        // Pointer type (1)
        if (type == 1)
        {
            int ptrSize = (ctrl >> 3) & 0x3;
            int valBits = ctrl & 0x7;
            if (pos + ptrSize + 1 > data.Length) throw new InvalidDataException("Truncated MMDB pointer.");
            uint ptr = ptrSize switch
            {
                0 => (uint)((valBits << 8) | data[pos]),
                1 => (uint)(((valBits << 16) | (data[pos] << 8) | data[pos + 1]) + 2048),
                2 => (uint)(((valBits << 24) | (data[pos] << 16) | (data[pos + 1] << 8) | data[pos + 2]) + 526336),
                3 => BinaryPrimitives.ReadUInt32BigEndian(data.AsSpan(pos, 4)),
                _ => 0,
            };
            pos += ptrSize + 1;
            var (pointed, _) = DecodeValue(data, checked(dataBase + (int)ptr), dataBase, depth + 1);
            return (pointed, pos);
        }

        int sizeBits = ctrl & 0x1F;
        if (type == 14) // boolean uses size bits directly with 0 payload bytes
            return (sizeBits != 0, pos);

        int size = ReadSize(data, ref pos, sizeBits);
        if (pos + size > data.Length)
            throw new InvalidDataException("Truncated MMDB payload.");

        switch (type)
        {
            case 2: // UTF-8 string
            {
                var str = Encoding.UTF8.GetString(data, pos, size);
                return (str, pos + size);
            }
            case 5: // uint16
            case 6: // uint32
            case 9: // uint64
            {
                ulong v = 0;
                for (int i = 0; i < size; i++) v = (v << 8) | data[pos + i];
                return (v, pos + size);
            }
            case 8: // int32
            {
                int v = 0;
                for (int i = 0; i < size; i++) v = (v << 8) | data[pos + i];
                return (v, pos + size);
            }
            case 7: // map
            {
                var map = new Dictionary<string, object?>(Math.Min(size, 64), StringComparer.Ordinal);
                for (int i = 0; i < size; i++)
                {
                    var (kObj, p1) = DecodeValue(data, pos, dataBase, depth + 1);
                    var (vObj, p2) = DecodeValue(data, p1, dataBase, depth + 1);
                    pos = p2;
                    if (kObj is string key) map[key] = vObj;
                }
                return (map, pos);
            }
            case 11: // array
            {
                var arr = new List<object?>(Math.Min(size, 64));
                for (int i = 0; i < size; i++)
                {
                    var (item, pNext) = DecodeValue(data, pos, dataBase, depth + 1);
                    pos = pNext;
                    arr.Add(item);
                }
                return (arr, pos);
            }
            default:
                // double(3), bytes(4), uint128(10), cache(12), end(13), float(15)
                return (null, pos + size);
        }
    }

    private static int ReadSize(byte[] data, ref int pos, int sizeBits)
    {
        if (sizeBits < 29) return sizeBits;
        if (sizeBits == 29)
        {
            if (pos >= data.Length) throw new InvalidDataException("Truncated MMDB size.");
            return 29 + data[pos++];
        }
        if (sizeBits == 30)
        {
            if (pos + 2 > data.Length) throw new InvalidDataException("Truncated MMDB size.");
            int v = 285 + ((data[pos] << 8) | data[pos + 1]);
            pos += 2;
            return v;
        }
        if (pos + 3 > data.Length) throw new InvalidDataException("Truncated MMDB size.");
        int large = 65821 + ((data[pos] << 16) | (data[pos + 1] << 8) | data[pos + 2]);
        pos += 3;
        return large;
    }

    private static int LastIndexOfMarker(byte[] haystack, int minStart)
    {
        int limit = haystack.Length - MagicMarker.Length;
        for (int i = limit; i >= minStart; i--)
        {
            bool match = true;
            for (int j = 0; j < MagicMarker.Length; j++)
            {
                if (haystack[i + j] != MagicMarker[j]) { match = false; break; }
            }
            if (match) return i;
        }
        return -1;
    }

    private static int GetInt(Dictionary<string, object?> map, string key) =>
        map.TryGetValue(key, out var v) ? checked((int)ConvertToUInt64(v)) : 0;

    private static ulong ConvertToUInt64(object? v) => v switch
    {
        ulong u => u,
        int i when i >= 0 => (ulong)i,
        long l when l >= 0 => (ulong)l,
        _ => 0,
    };
}
