using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace PSO2NGSRuLauncher
{
    internal static class Crc32
    {
        private static readonly uint[] Table = BuildTable();

        private static uint[] BuildTable()
        {
            uint[] t = new uint[256];
            for (uint i = 0; i < 256; i++)
            {
                uint c = i;
                for (int k = 0; k < 8; k++)
                    c = ((c & 1) != 0) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
                t[i] = c;
            }
            return t;
        }

        public static uint Compute(byte[] data, int offset, int length)
        {
            uint c = 0xFFFFFFFFu;
            int end = offset + length;
            for (int i = offset; i < end; i++)
                c = Table[(c ^ data[i]) & 0xFF] ^ (c >> 8);
            return c ^ 0xFFFFFFFFu;
        }
    }

    // Ultra-fast streaming JSON flat string-dictionary parser (5x-10x faster than JavaScriptSerializer on 4MB+ dicts)
    internal static class FastJson
    {
        public static Dictionary<string, string> ParseStringDict(string json)
        {
            var dict = new Dictionary<string, string>(36000, StringComparer.Ordinal);
            if (string.IsNullOrEmpty(json)) return dict;
            int n = json.Length;
            int i = 0;
            SkipWs(json, ref i, n);
            if (i >= n || json[i] != '{') return dict;
            i++;
            var sb = new StringBuilder(256);
            while (i < n)
            {
                SkipWs(json, ref i, n);
                if (i >= n || json[i] == '}') break;
                if (json[i] == ',') { i++; continue; }
                string key = ReadString(json, ref i, n, sb);
                SkipWs(json, ref i, n);
                if (i >= n || json[i] != ':') break;
                i++;
                SkipWs(json, ref i, n);
                if (i < n && json[i] == '"')
                {
                    string val = ReadString(json, ref i, n, sb);
                    dict[key] = val;
                }
                else
                {
                    // Skip non-string value if any
                    while (i < n && json[i] != ',' && json[i] != '}') i++;
                }
            }
            return dict;
        }

        private static void SkipWs(string s, ref int i, int n)
        {
            while (i < n)
            {
                char c = s[i];
                if (c == ' ' || c == '\t' || c == '\r' || c == '\n' || c == '\uFEFF') i++;
                else break;
            }
        }

        private static string ReadString(string s, ref int i, int n, StringBuilder sb)
        {
            if (i >= n || s[i] != '"') throw new InvalidDataException("Ожидалась строка JSON.");
            i++;
            int start = i;
            // Fast path: no backslash escapes
            while (i < n)
            {
                char c = s[i];
                if (c == '"')
                {
                    string res = s.Substring(start, i - start);
                    i++;
                    return res;
                }
                if (c == '\\') break;
                i++;
            }
            sb.Length = 0;
            if (i > start) sb.Append(s, start, i - start);
            while (i < n)
            {
                char c = s[i++];
                if (c == '"') return sb.ToString();
                if (c == '\\' && i < n)
                {
                    char esc = s[i++];
                    switch (esc)
                    {
                        case '"': sb.Append('"'); break;
                        case '\\': sb.Append('\\'); break;
                        case '/': sb.Append('/'); break;
                        case 'b': sb.Append('\b'); break;
                        case 'f': sb.Append('\f'); break;
                        case 'n': sb.Append('\n'); break;
                        case 'r': sb.Append('\r'); break;
                        case 't': sb.Append('\t'); break;
                        case 'u':
                            if (i + 4 <= n)
                            {
                                int code = (HexVal(s[i]) << 12) | (HexVal(s[i + 1]) << 8) | (HexVal(s[i + 2]) << 4) | HexVal(s[i + 3]);
                                sb.Append((char)code);
                                i += 4;
                            }
                            break;
                        default: sb.Append(esc); break;
                    }
                }
                else
                {
                    sb.Append(c);
                }
            }
            return sb.ToString();
        }

        private static int HexVal(char c)
        {
            if (c >= '0' && c <= '9') return c - '0';
            if (c >= 'a' && c <= 'f') return c - 'a' + 10;
            if (c >= 'A' && c <= 'F') return c - 'A' + 10;
            return 0;
        }
    }

    internal static class OodleNative
    {
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr LoadLibrary(string lpFileName);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi, SetLastError = true)]
        private static extern IntPtr GetProcAddress(IntPtr hModule, string procName);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate long OodleDecompressDelegate(
            byte[] compBuf, long compBufSize,
            byte[] rawBuf, long rawLen,
            int fuzzSafe, int checkCRC, int verbosity,
            IntPtr decBufBase, long decBufSize,
            IntPtr fpCallback, IntPtr callbackUserData,
            IntPtr decoderMemory, long decoderMemorySize,
            int threadPhase);

        private static readonly object LoadLock = new object();
        private static OodleDecompressDelegate _decompress;
        private static string _loadedPath;

        public static string LoadedDllPath
        {
            get { return _loadedPath; }
        }

        public static void EnsureLoaded(string pso2BinDir, string fallbackFile)
        {
            if (_decompress != null) return;
            lock (LoadLock)
            {
                if (_decompress != null) return;
                var searchDirs = new List<string>();
                if (!string.IsNullOrEmpty(pso2BinDir) && Directory.Exists(pso2BinDir))
                    searchDirs.Add(pso2BinDir);
                

                foreach (string dir in searchDirs)
                {
                    string[] dlls = Directory.GetFiles(dir, "oo2core_*_win64*.dll");
                    Array.Sort(dlls, StringComparer.OrdinalIgnoreCase);
                    Array.Reverse(dlls);
                    foreach (string dll in dlls)
                    {
                        IntPtr h = LoadLibrary(dll);
                        if (h == IntPtr.Zero) continue;
                        IntPtr p = GetProcAddress(h, "OodleLZ_Decompress");
                        if (p == IntPtr.Zero) continue;
                        _decompress = (OodleDecompressDelegate)Marshal.GetDelegateForFunctionPointer(p, typeof(OodleDecompressDelegate));
                        _loadedPath = dll;
                        return;
                    }
                }
                // Optional user-provided library from the original ARKS package, verified by the launcher.
                if (!String.IsNullOrEmpty(fallbackFile) && File.Exists(fallbackFile) &&
                    ArchiveTransaction.HashFile(fallbackFile).Equals("D5440627BBDE1EF2D9730976DD90C5189D874FB7BB808669734E598CDFDBA8D9", StringComparison.OrdinalIgnoreCase))
                {
                    IntPtr h = LoadLibrary(fallbackFile);
                    if (h != IntPtr.Zero)
                    {
                        IntPtr proc = GetProcAddress(h, "OodleLZ_Decompress");
                        if (proc != IntPtr.Zero)
                        {
                            _decompress = (OodleDecompressDelegate)Marshal.GetDelegateForFunctionPointer(proc, typeof(OodleDecompressDelegate));
                            _loadedPath = fallbackFile;
                            return;
                        }
                    }
                }
                throw new FileNotFoundException("Не найдена библиотека Oodle (oo2core_*_win64*.dll) в pso2_bin. Можно положить проверенный oo2core_8_win64_.dll из старого ARKS рядом с Lockdown Localization.");
            }
        }

        public static byte[] Decompress(byte[] comp, int rawLen)
        {
            if (_decompress == null)
                throw new InvalidOperationException("Oodle DLL не загружена.");
            byte[] raw = new byte[rawLen];
            long res = _decompress(comp, comp.Length, raw, rawLen, 1, 0, 0, IntPtr.Zero, 0, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 0, 0);
            if (res != rawLen)
                throw new InvalidDataException("Ошибка распаковки Oodle: получено " + res + " из " + rawLen + " байт.");
            return raw;
        }
    }

    internal static class IceV4Patcher
    {
        private class Entry
        {
            public string FileName;
            public byte[] HeaderPrefix;
            public byte[] NameBytes;
            public byte[] ExtraData;
            public byte[] Data;
            public byte[] OriginalBlock;
            public bool Changed;
        }

        private static List<Entry> ParseGroupEntries(byte[] raw, int expectedCount)
        {
            var list = new List<Entry>(expectedCount);
            int pos = 0;
            for (int i = 0; i < expectedCount; i++)
            {
                if (pos + 0x40 > raw.Length)
                    throw new InvalidDataException("Неожиданный конец группы ICE.");
                int totalSize = BitConverter.ToInt32(raw, pos + 4);
                int dataSize = BitConverter.ToInt32(raw, pos + 8);
                int headerSize = BitConverter.ToInt32(raw, pos + 12);
                int nameLen = BitConverter.ToInt32(raw, pos + 16);
                if (totalSize < headerSize || headerSize < 0x40 || pos + totalSize > raw.Length || dataSize < 0 || headerSize + dataSize > totalSize)
                    throw new InvalidDataException("Повреждённый заголовок файла внутри ICE.");

                byte[] origBlock = new byte[totalSize];
                Buffer.BlockCopy(raw, pos, origBlock, 0, totalSize);

                byte[] hPref = new byte[0x40];
                Buffer.BlockCopy(raw, pos, hPref, 0, 0x40);

                int actualNameLen = Math.Min(nameLen, headerSize - 0x40);
                byte[] nBytes = new byte[actualNameLen];
                Buffer.BlockCopy(raw, pos + 0x40, nBytes, 0, actualNameLen);
                string fn = Encoding.ASCII.GetString(nBytes).TrimEnd('\0');

                int extraLen = headerSize - 0x40 - actualNameLen;
                byte[] extra = new byte[extraLen];
                if (extraLen > 0)
                    Buffer.BlockCopy(raw, pos + 0x40 + actualNameLen, extra, 0, extraLen);

                byte[] data = new byte[dataSize];
                if (dataSize > 0)
                    Buffer.BlockCopy(raw, pos + headerSize, data, 0, dataSize);

                list.Add(new Entry
                {
                    FileName = fn,
                    HeaderPrefix = hPref,
                    NameBytes = nBytes,
                    ExtraData = extra,
                    Data = data,
                    OriginalBlock = origBlock,
                    Changed = false
                });
                pos += totalSize;
            }
            return list;
        }

        private static byte[] BuildGroupRaw(List<Entry> entries)
        {
            using (var ms = new MemoryStream())
            {
                foreach (Entry e in entries)
                {
                    if (!e.Changed)
                    {
                        ms.Write(e.OriginalBlock, 0, e.OriginalBlock.Length);
                        continue;
                    }
                    int headerSize = 0x40 + e.NameBytes.Length + e.ExtraData.Length;
                    int rawTotal = headerSize + e.Data.Length;
                    int pad = (16 - (rawTotal % 16)) % 16;
                    int totalSize = rawTotal + pad;

                    byte[] hdr = new byte[0x40];
                    Buffer.BlockCopy(e.HeaderPrefix, 0, hdr, 0, 0x40);
                    Buffer.BlockCopy(BitConverter.GetBytes(totalSize), 0, hdr, 4, 4);
                    Buffer.BlockCopy(BitConverter.GetBytes(e.Data.Length), 0, hdr, 8, 4);
                    Buffer.BlockCopy(BitConverter.GetBytes(headerSize), 0, hdr, 12, 4);

                    ms.Write(hdr, 0, 0x40);
                    ms.Write(e.NameBytes, 0, e.NameBytes.Length);
                    if (e.ExtraData.Length > 0) ms.Write(e.ExtraData, 0, e.ExtraData.Length);
                    if (e.Data.Length > 0) ms.Write(e.Data, 0, e.Data.Length);
                    for (int p = 0; p < pad; p++) ms.WriteByte(0);
                }
                return ms.ToArray();
            }
        }

        public static Tuple<byte[], int> BuildIce(string icePath, int mode, Func<string, byte[], byte[]> replacer)
        {
            byte[] ice = File.ReadAllBytes(icePath);
            if (ice.Length < 0x150 || Encoding.ASCII.GetString(ice, 0, 4) != "ICE\0")
                throw new InvalidDataException("Файл не является ICE-архивом.");
            int ver = BitConverter.ToInt32(ice, 8);
            if (ver != 4)
                throw new InvalidDataException("Поддерживается только ICE v4 (найдена v" + ver + ").");
            uint flags = BitConverter.ToUInt32(ice, 0x18);

            int[] raw = new int[2], comp = new int[2], counts = new int[2];
            uint[] crc = new uint[2];
            byte[][] stored = new byte[2][];
            int cursor = 0x150;
            for (int i = 0; i < 2; i++)
            {
                int h = 0x120 + i * 16;
                raw[i] = BitConverter.ToInt32(ice, h);
                comp[i] = BitConverter.ToInt32(ice, h + 4);
                counts[i] = BitConverter.ToInt32(ice, h + 8);
                crc[i] = BitConverter.ToUInt32(ice, h + 12);
                int len = (comp[i] > 0) ? comp[i] : raw[i];
                if (len < 0 || cursor + len > ice.Length)
                    throw new InvalidDataException("Некорректный размер группы ICE.");
                stored[i] = new byte[len];
                Buffer.BlockCopy(ice, cursor, stored[i], 0, len);
                cursor += len;
            }
            if (cursor != ice.Length)
                throw new InvalidDataException("Неожиданные хвосты данных в ICE.");

            int changedCount = 0;
            for (int i = 0; i < 2; i++)
            {
                if (mode != 0 && mode != i + 1) continue;
                if (counts[i] == 0 || stored[i].Length == 0) continue;
                byte[] groupRaw;
                if (comp[i] > 0)
                {
                    if ((flags & 1u) == 0 && (flags & 8u) == 0)
                        throw new InvalidDataException("Неподдерживаемый флаг сжатия ICE (" + flags + ").");
                    groupRaw = OodleNative.Decompress(stored[i], raw[i]);
                }
                else
                {
                    groupRaw = stored[i];
                }

                var entries = ParseGroupEntries(groupRaw, counts[i]);
                int changed = 0;
                foreach (Entry e in entries)
                {
                    byte[] replaced = replacer(e.FileName, e.Data);
                    if (replaced != null)
                    {
                        e.Data = replaced;
                        e.Changed = true;
                        changed++;
                    }
                }
                if (changed == 0) continue;

                byte[] rebuilt = BuildGroupRaw(entries);
                var check = ParseGroupEntries(rebuilt, counts[i]);
                for (int k = 0; k < entries.Count; k++)
                {
                    if (entries[k].FileName != check[k].FileName || entries[k].Data.Length != check[k].Data.Length)
                        throw new InvalidDataException("Проверка пересборки ICE не пройдена.");
                }
                stored[i] = rebuilt;
                raw[i] = rebuilt.Length;
                comp[i] = 0;
                crc[i] = Crc32.Compute(rebuilt, 0, rebuilt.Length);
                changedCount += changed;
            }
            if (changedCount == 0) return Tuple.Create<byte[], int>(null, 0);

            int total = checked(0x150 + stored[0].Length + stored[1].Length);
            byte[] result = new byte[total];
            Buffer.BlockCopy(ice, 0, result, 0, 0x150);
            int pos = 0x150;
            for (int i = 0; i < 2; i++)
            {
                int h = 0x120 + i * 16;
                Buffer.BlockCopy(stored[i], 0, result, pos, stored[i].Length);
                pos += stored[i].Length;
                Buffer.BlockCopy(BitConverter.GetBytes(raw[i]), 0, result, h, 4);
                Buffer.BlockCopy(BitConverter.GetBytes(comp[i]), 0, result, h + 4, 4);
                Buffer.BlockCopy(BitConverter.GetBytes(counts[i]), 0, result, h + 8, 4);
                Buffer.BlockCopy(BitConverter.GetBytes(crc[i]), 0, result, h + 12, 4);
            }
            Buffer.BlockCopy(BitConverter.GetBytes(Crc32.Compute(result, 0x150, result.Length - 0x150)), 0, result, 0x14, 4);
            Buffer.BlockCopy(BitConverter.GetBytes(total), 0, result, 0x1C, 4);
            return Tuple.Create(result, changedCount);
        }
    }

    internal static class NiflPatcher
    {
        internal static void ValidateLayout(byte[] blob)
        {
            if (blob.Length < 48 || blob[0] != 'N' || blob[1] != 'I' || blob[2] != 'F' || blob[3] != 'L')
                throw new InvalidDataException("Некорректный NIFL.");
            int ro = BitConverter.ToInt32(blob, 12), no = BitConverter.ToInt32(blob, 20);
            if (ro != 32 || no < ro + 16 || no + 16L > blob.Length ||
                blob[ro] != 'R' || blob[ro + 1] != 'E' || blob[ro + 2] != 'L' || blob[ro + 3] != '0' ||
                blob[no] != 'N' || blob[no + 1] != 'O' || blob[no + 2] != 'F' || blob[no + 3] != '0')
                throw new InvalidDataException("Неподдерживаемая структура NIFL.");
            int ns = BitConverter.ToInt32(blob, no + 4), nc = BitConverter.ToInt32(blob, no + 8), rs = BitConverter.ToInt32(blob, ro + 8);
            long start = rs + 8L, relLen = no - ro;
            if (ns < 8 || nc < 0 || nc > 1000000 || no + 8L + ns > blob.Length || 16L + nc * 4L > 8L + ns || start < 8 || start > relLen)
                throw new InvalidDataException("Некорректные таблицы NIFL.");
            for (int i = 0; i < nc; i++)
            {
                int ptr = BitConverter.ToInt32(blob, no + 16 + i * 4);
                if (ptr < 0 || ptr + 4L > start) throw new InvalidDataException("Указатель NIFL вне таблицы.");
                int val = BitConverter.ToInt32(blob, ro + ptr);
                if (val < 0 || val >= relLen) throw new InvalidDataException("Указатель NIFL вне REL0.");
            }
        }

        public static Tuple<byte[], int> Rebuild(byte[] blob, Dictionary<string, string> translations)
        {
            if (blob.Length < 48 || blob[0] != 'N' || blob[1] != 'I' || blob[2] != 'F' || blob[3] != 'L')
                return Tuple.Create(blob, 0);

            ValidateLayout(blob);
            int rel0Off = BitConverter.ToInt32(blob, 12);
            int nof0Off = BitConverter.ToInt32(blob, 20);
            if (nof0Off + 16 > blob.Length)
                return Tuple.Create(blob, 0);

            int rStrOff = BitConverter.ToInt32(blob, rel0Off + 8);
            int nSize = BitConverter.ToInt32(blob, nof0Off + 4);
            int nCount = BitConverter.ToInt32(blob, nof0Off + 8);

            int[] ptrs = new int[nCount];
            for (int i = 0; i < nCount; i++)
                ptrs[i] = BitConverter.ToInt32(blob, nof0Off + 16 + i * 4);

            int rel0Len = nof0Off - rel0Off;
            int strAreaStart = rStrOff + 8;

            var ptrVals = new Dictionary<int, int>(nCount);
            var ptrSet = new HashSet<int>(ptrs);
            var strOffSet = new SortedSet<int>();

            foreach (int p in ptrs)
            {
                int val = BitConverter.ToInt32(blob, rel0Off + p);
                ptrVals[p] = val;
                if (val >= strAreaStart)
                    strOffSet.Add(val);
            }

            var valOffs = new HashSet<int>();
            foreach (int p in ptrs)
            {
                if (ptrSet.Contains(p + 4) && ptrVals[p] >= strAreaStart && ptrVals[p + 4] >= strAreaStart)
                {
                    int kOff = ptrVals[p];
                    if (kOff + 1 < rel0Len && blob[rel0Off + kOff + 1] != 0)
                        valOffs.Add(ptrVals[p + 4]);
                }
            }

            int[] strOffs = strOffSet.ToArray();
            var offMap = new Dictionary<int, int>(strOffs.Length);
            int replaced = 0;

            using (var newStrArea = new MemoryStream(Math.Max(256, rel0Len - strAreaStart)))
            {
                for (int i = 0; i < strOffs.Length; i++)
                {
                    int oldOff = strOffs[i];
                    int endOff = (i + 1 < strOffs.Length) ? strOffs[i + 1] : rel0Len;
                    int chunkLen = endOff - oldOff;
                    offMap[oldOff] = strAreaStart + (int)newStrArea.Length;

                    bool patched = false;
                    if (translations != null && valOffs.Contains(oldOff))
                    {
                        int u16End = 0;
                        int absOff = rel0Off + oldOff;
                        while (u16End + 1 < chunkLen)
                        {
                            if (blob[absOff + u16End] == 0 && blob[absOff + u16End + 1] == 0)
                                break;
                            u16End += 2;
                        }
                        if (u16End > 0)
                        {
                            string origText = Encoding.Unicode.GetString(blob, absOff, u16End);
                            string ruText;
                            if (translations.TryGetValue(origText, out ruText) && !string.IsNullOrEmpty(ruText) && origText != ruText && ruText.IndexOf('\0') < 0)
                            {
                                byte[] enc = Encoding.Unicode.GetBytes(ruText);
                                newStrArea.Write(enc, 0, enc.Length);
                                newStrArea.WriteByte(0);
                                newStrArea.WriteByte(0);
                                while (newStrArea.Length % 4 != 0)
                                    newStrArea.WriteByte(0);
                                replaced++;
                                patched = true;
                            }
                        }
                    }

                    if (!patched)
                        newStrArea.Write(blob, rel0Off + oldOff, chunkLen);
                }

                while (newStrArea.Length % 4 != 0)
                    newStrArea.WriteByte(0);

                if (replaced == 0)
                    return Tuple.Create(blob, 0);

                byte[] prefix = new byte[strAreaStart];
                Buffer.BlockCopy(blob, rel0Off, prefix, 0, strAreaStart);

                foreach (KeyValuePair<int, int> kv in ptrVals)
                {
                    if (kv.Value >= strAreaStart)
                    {
                        byte[] b = BitConverter.GetBytes(offMap[kv.Value]);
                        Buffer.BlockCopy(b, 0, prefix, kv.Key, 4);
                    }
                }

                byte[] strBytes = newStrArea.ToArray();
                int newRel0Total = prefix.Length + strBytes.Length;
                Buffer.BlockCopy(BitConverter.GetBytes(newRel0Total - 8), 0, prefix, 4, 4);

                byte[] newNifl = new byte[32];
                Buffer.BlockCopy(blob, 0, newNifl, 0, 32);
                Buffer.BlockCopy(BitConverter.GetBytes(newRel0Total), 0, newNifl, 16, 4);
                Buffer.BlockCopy(BitConverter.GetBytes(rel0Off + newRel0Total), 0, newNifl, 20, 4);

                int nof0BlockLen = 8 + nSize;
                int nendStart = nof0Off + nof0BlockLen;
                int nendLen = blob.Length - nendStart;

                using (var outMs = new MemoryStream(32 + newRel0Total + nof0BlockLen + nendLen))
                {
                    outMs.Write(newNifl, 0, 32);
                    outMs.Write(prefix, 0, prefix.Length);
                    outMs.Write(strBytes, 0, strBytes.Length);
                    outMs.Write(blob, nof0Off, nof0BlockLen);
                    if (nendLen > 0)
                        outMs.Write(blob, nendStart, nendLen);
                    byte[] result = outMs.ToArray();
                    ValidateLayout(result);
                    return Tuple.Create(result, replaced);
                }
            }
        }
    }

}
