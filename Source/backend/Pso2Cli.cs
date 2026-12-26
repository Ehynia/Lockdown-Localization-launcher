using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using System.Text.RegularExpressions;

[assembly: System.Reflection.AssemblyTitle("Lockdown Localization PSO2 helper")]
[assembly: System.Reflection.AssemblyProduct("Lockdown Localization")]
[assembly: System.Reflection.AssemblyDescription("Local PSO2 translation resource installer")]
[assembly: System.Reflection.AssemblyVersion("1.30.0.0")]
[assembly: System.Reflection.AssemblyFileVersion("1.30.0.0")]

namespace PSO2NGSRuLauncher {
 internal static class Pso2Cli {
  static readonly string Font = @"win32reboot_na\63\2f73ed72ddda71911ab9020945a949";
  static readonly string[] UiIce = {
   @"win32reboot_na\a1\d84c3c748cebdb6fc42f66b73d2e57",
   @"win32reboot_na\d1\a6707ce36a4aeac82c64bd953bb16c",
   @"win32reboot_na\97\3cad0e5aefd4ec550d8d39b2eeaf44",
   @"win32reboot_na\7d\4907b3e04afdbc9d248aa780ca839c",
   @"win32reboot_na\db\0ab4a36cca33dafbfd65a694da9b8c",
   @"win32reboot_na\c2\6104502c9fd25684a3744614bcbad3",
   @"win32reboot_na\0f\1f7532fc2a1825c34f9c792bbafb8e",
   @"win32reboot_na\12\c816dea1af602eb62e63e90cf46965",
   @"win32reboot_na\0d\c0af45f5143d5fffc6843d38febb5e",
   @"win32reboot_na\94\8045c31e27be83f4191dfab45611ca",
   @"win32reboot_na\b2\0846ac2dc543595f5d04755209cfc6",
   @"win32reboot_na\0d\77dcfd2795db5d08b4e530440613bc",
   @"win32reboot_na\1b\031d0e9ea70e34eec6c85aee3e702c",
   @"win32reboot_na\36\c7c4f7cd446cd265c91921668f84aa",
   @"win32reboot_na\39\2ceabb6edfa2e1dc98e0ddef8a9efb",
   @"win32reboot_na\96\f6597fb0c01737d7fbb1ab41a74390",
   @"win32reboot_na\bb\7b0440e991951da258328cfb85514d",
   @"win32reboot_na\15\224b16b0bdc35255138d04cf79c46f",
   @"win32reboot_na\69\44541bfb5a6e6fd11b9e3911fb464b",
   @"win32reboot_na\94\c80775defb5f763b82a7d4f72aad1c",
   @"win32reboot_na\a0\0c1a901abbf5e2357838a3591b8928",
   @"win32reboot_na\fa\a0c4ca863f9d3f3366348304461904",
  };
  static void Say(string s) { Console.WriteLine(s); }
  static int Main(string[] a) {
   Console.OutputEncoding = Encoding.UTF8;
   if(a.Length != 7 || (a[0] != "install" && a[0] != "restore")) { Say("Invalid arguments."); return 1; }
   try {
    string game=Path.GetFullPath(a[1]), data=Path.Combine(game,"data"), payload=Path.GetFullPath(a[2]), state=Path.GetFullPath(a[3]), backup=Path.Combine(state,"backup"), marker=Path.Combine(state,"status.txt");
    if (!File.Exists(Path.Combine(game,"pso2.exe")) || !Directory.Exists(Path.Combine(data,"win32reboot_na"))) throw new IOException("PSO2 Global client not found.");
    if (!Regex.IsMatch(a[5],@"\A[0-9a-f]{64}\z")) throw new IOException("Invalid package hash.");
    ArchiveTransaction.EnsureGameClosed(true);
    Directory.CreateDirectory(state);
    using(var guard=new FileStream(Path.Combine(state,"run.lock"),FileMode.OpenOrCreate,FileAccess.ReadWrite,FileShare.None)) {
     if(File.Exists(marker)) File.Delete(marker);
     string restored=Path.Combine(state,"restored.txt");if(File.Exists(restored))File.Delete(restored);
     int errors=0, changed=0, missing=0; string sentinel=null;
     if(a[0]=="restore") {
      if(!Directory.Exists(backup)) { File.WriteAllText(restored,"restored"); return 0; }
      foreach(string f in Directory.GetFiles(backup,"*",SearchOption.AllDirectories)) {
       if(f.EndsWith(".state",StringComparison.OrdinalIgnoreCase)) continue;
       string rel=f.Substring(backup.Length).TrimStart('\\','/');
       if(!ArchiveTransaction.ValidRelative(rel)) continue;
       try { ArchiveTransaction.EnsureGameClosed(true); ArchiveTransaction.Open(data,backup,rel).Restore(); changed++; }
       catch(Exception e) { errors++; Say("Restore skipped: "+rel+" | "+e.Message); }
      }
      Say("Restore: "+changed+" | errors: "+errors); if(errors==0)File.WriteAllText(restored,"restored");return errors==0 ? 0 : 2;
     }
     var dictionary=FastJson.ParseStringDict(File.ReadAllText(Path.Combine(payload,"translations.json"),Encoding.UTF8));
     if(dictionary.Count==0) throw new IOException("Empty localization dictionary.");
     var paths=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
     foreach(string l in File.ReadAllLines(Path.Combine(payload,"archives_all.txt"),Encoding.UTF8).Concat(UiIce)) {
      string rel=l.Trim();
      if(rel.Length==0 || rel.StartsWith("#")) continue;
      if(!ArchiveTransaction.ValidRelative(rel)) throw new IOException("Invalid archive path.");
      if(!rel.Equals(Font,StringComparison.OrdinalIgnoreCase)) paths.Add(rel);
     }
     string font=Path.GetFullPath(a[4]);
     if(!File.Exists(font) || !(font.EndsWith(".ttf",StringComparison.OrdinalIgnoreCase)||font.EndsWith(".otf",StringComparison.OrdinalIgnoreCase))) throw new IOException("Select a Cyrillic font (.ttf/.otf).");
     byte[] fontBytes=File.ReadAllBytes(font);
     if(fontBytes.Length<12 || fontBytes.Length>64*1024*1024) throw new IOException("Invalid font.");
     OodleNative.EnsureLoaded(game,a[6]);
     // Ensure the font resource is supported BEFORE editing text.
     ArchiveTransaction.EnsureGameClosed(true);
     var fontTxn=ArchiveTransaction.Open(data,backup,Font);
     var fontResult=IceV4Patcher.BuildIce(fontTxn.Source,1,delegate(string n,byte[] oldBytes) {
      string low=n.ToLowerInvariant();
      return (low=="dfhsgothicrpro6n-w7.otf"||low=="dfp-kakougothic-w5.ttf") ? fontBytes : null;
     });
     if(fontResult.Item2==0) throw new IOException("Supported font resource not found. No text was installed.");
     fontTxn.Commit(fontResult.Item1);
     changed++;
     foreach(string rel in paths.OrderBy(x=>x,StringComparer.OrdinalIgnoreCase)) {
      try {
       ArchiveTransaction.EnsureGameClosed(false);
       if(!File.Exists(Path.Combine(data,rel))) { missing++; continue; }
       var transaction=ArchiveTransaction.Open(data,backup,rel);
       var result=IceV4Patcher.BuildIce(transaction.Source,0,delegate(string name,byte[] oldBytes) {
        if(!name.EndsWith(".text",StringComparison.OrdinalIgnoreCase))return null;
        var r=NiflPatcher.Rebuild(oldBytes,dictionary);return r.Item2>0 ? r.Item1 : null;
       });
       if(result.Item2>0) { transaction.Commit(result.Item1); changed++; if(sentinel==null) sentinel=rel; }
      } catch(Exception e) { errors++; Say("Skipped: "+rel+" | "+e.Message); ArchiveTransaction.EnsureGameClosed(true); }
     }
     Say("Changed: "+changed+" | missing: "+missing+" | errors: "+errors);
     if(errors!=0 || missing!=0 || sentinel==null) return 2;
     // Marker asserts completeness only for this known corpus; do not claim new client versions are covered.
     // Anchor verifies the current binary still matches the translated archive.
     string exeHash=ArchiveTransaction.HashFile(Path.Combine(game,"pso2.exe"));
     string hash=ArchiveTransaction.HashFile(Path.Combine(data,sentinel));
     string status=a[5]+"\n"+sentinel+"\n"+hash.ToLowerInvariant()+"\n"+exeHash.ToLowerInvariant()+"\n";
     File.WriteAllText(marker,status,new UTF8Encoding(false)); return 0;
    }
   } catch(Exception e) { Say(e.Message); return 1; }
  }
 }
}
