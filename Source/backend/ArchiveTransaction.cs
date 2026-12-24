using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;

namespace PSO2NGSRuLauncher
{
    // Backups are created only when an archive is actually changed. A hash guard prevents
    // an earlier game version from silently overwriting newly updated game files.
    internal sealed class ArchiveTransaction
    {
        private static readonly Regex RelRegex = new Regex(@"\A(?:win32reboot_na|win32_na)\\[0-9a-f]{2}\\[0-9a-f]{30}\z", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
        private static readonly Regex HashRegex = new Regex(@"\A[0-9A-F]{64}\z", RegexOptions.CultureInvariant | RegexOptions.Compiled);
        private static readonly object ProcLock = new object();
        private static long LastProcCheckTick = 0;

        private readonly string current, backup, state, currentHash, originalHash;
        public string Source { get; private set; }

        public static bool ValidRelative(string rel)
        {
            return rel != null && RelRegex.IsMatch(rel);
        }

        internal static string HashFile(string path)
        {
            using (var sha = SHA256.Create())
            using (var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read, 65536))
                return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
        }

        private static void CheckPath(string path)
        {
            for (string p = Path.GetFullPath(path); !String.IsNullOrEmpty(p); p = Path.GetDirectoryName(p))
            {
                if ((File.Exists(p) || Directory.Exists(p)) && (File.GetAttributes(p) & FileAttributes.ReparsePoint) != 0)
                    throw new IOException("Reparse point: " + p);
            }
        }
        private static string HashBytes(byte[] bytes)
        {
            using (var sha = SHA256.Create())
                return BitConverter.ToString(sha.ComputeHash(bytes)).Replace("-", "");
        }

        private ArchiveTransaction(string dataDir, string backupDir, string rel)
        {
            if (!ValidRelative(rel)) throw new InvalidDataException("Недопустимый путь ICE.");
            current = Path.Combine(dataDir, rel);
            CheckPath(current);
            backup = Path.Combine(backupDir, rel);
            CheckPath(backup);
            state = backup + ".state";
            currentHash = HashFile(current);
            if (!File.Exists(backup))
            {
                if (File.Exists(state)) throw new InvalidDataException("Утерян оригинальный бэкап ICE.");
                Source = current;
                originalHash = currentHash;
                return;
            }
            originalHash = HashFile(backup);
            if (File.Exists(state))
            {
                var hashes = File.ReadAllLines(state);
                if (hashes.Length != 3 || hashes[0] != originalHash || hashes.Any(x => !HashRegex.IsMatch(x)))
                    throw new InvalidDataException("Бэкап или файл состояния повреждён.");
                if (currentHash != originalHash && currentHash != hashes[1] && currentHash != hashes[2])
                    throw new InvalidDataException("ICE изменён извне или обновлён. Восстановите оригиналы через Steam.");
            }
            else if (currentHash != originalHash)
                throw new InvalidDataException("Нет подтверждённого состояния бэкапа.");
            Source = backup;
        }

        public static ArchiveTransaction Open(string dataDir, string backupDir, string rel)
        {
            return new ArchiveTransaction(dataDir, backupDir, rel);
        }

        public static void EnsureGameClosed(bool force)
        {
            long now = Stopwatch.GetTimestamp();
            long interval = Stopwatch.Frequency * 2; // 2 seconds throttle during batch operations
            lock (ProcLock)
            {
                if (!force && (now - LastProcCheckTick) < interval)
                    return;
                LastProcCheckTick = now;
                if (Process.GetProcessesByName("pso2").Length != 0 || Process.GetProcessesByName("pso2launcher").Length != 0)
                    throw new IOException("Закройте игру и официальный лаунчер.");
            }
        }

        private static void WriteAtomic(string path, byte[] content, string expectedHash, bool allowReplace)
        {
            string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None, 65536))
                {
                    stream.Write(content, 0, content.Length);
                    stream.Flush(true);
                }
                if (HashFile(temp) != expectedHash)
                    throw new IOException("Контрольная сумма временного файла не совпала.");
                if (File.Exists(path))
                {
                    if (!allowReplace) throw new IOException("Резервная копия уже существует.");
                    File.Replace(temp, path, null);
                }
                else
                {
                    File.Move(temp, path);
                }
            }
            finally
            {
                if (File.Exists(temp))
                {
                    try { File.Delete(temp); } catch { }
                }
            }
        }

        public void Commit(byte[] result)
        {
            if (result == null || result.Length < 0x150) throw new InvalidDataException("Пустой результат пересборки.");
            EnsureGameClosed(false);
            string next = HashBytes(result);
            if (HashFile(current) != currentHash) throw new IOException("Game archive changed during processing.");
            if (next == currentHash) return;

            string dir = Path.GetDirectoryName(backup);
            if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);

            if (!File.Exists(backup))
            {
                byte[] original = File.ReadAllBytes(current);
                if (HashBytes(original) != originalHash) throw new IOException("Исходный ICE изменился.");
                WriteAtomic(backup, original, originalHash, false);
            }

            byte[] stateBytes = Encoding.ASCII.GetBytes(originalHash + "\n" + currentHash + "\n" + next + "\n");
            WriteAtomic(state, stateBytes, HashBytes(stateBytes), true);
            EnsureGameClosed(false);
            WriteAtomic(current, result, next, true);
        }

        public void Restore()
        {
            if (!File.Exists(backup)) throw new FileNotFoundException("Оригинал отсутствует.");
            if (HashFile(current) != currentHash) throw new IOException("Game archive changed during processing.");
            if (currentHash == originalHash) return;
            EnsureGameClosed(false);
            byte[] original = File.ReadAllBytes(backup);
            if (HashBytes(original) != originalHash) throw new IOException("Неверная контрольная сумма бэкапа.");
            byte[] stateBytes = Encoding.ASCII.GetBytes(originalHash + "\n" + currentHash + "\n" + originalHash + "\n");
            WriteAtomic(state, stateBytes, HashBytes(stateBytes), true);
            EnsureGameClosed(false);
            WriteAtomic(current, original, originalHash, true);
        }
    }
}
