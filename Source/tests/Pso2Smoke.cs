using System;
using System.Collections.Generic;
using System.Text;
using System.IO;
using PSO2NGSRuLauncher;
class Smoke {
 static void Check(bool a) { if(!a)throw new Exception("Test failed"); }
 static void Put(byte[] b,int at,int v){Buffer.BlockCopy(BitConverter.GetBytes(v),0,b,at,4);}
 static void Tag(byte[] b,int at,string s){Buffer.BlockCopy(Encoding.ASCII.GetBytes(s),0,b,at,4);}
 static int Main(){
  var dict=FastJson.ParseStringDict("{\"Start\":\"Начать\",\"End\":\"Конец\"}");
  Check(dict.Count==2&&dict["Start"]=="Начать");
  Check(ArchiveTransaction.ValidRelative(@"win32reboot_na\63\2f73ed72ddda71911ab9020945a949"));
  Check(!ArchiveTransaction.ValidRelative(@"..\anything\anything"));
  byte[] key=Encoding.Unicode.GetBytes("キー\0"),value=Encoding.Unicode.GetBytes("Start\0");
  int ro=32,start=24,keyOff=start,valOff=keyOff+8,relLen=valOff+12,no=ro+relLen;
  byte[] blob=new byte[no+24];
  Tag(blob,0,"NIFL");Put(blob,12,ro);Put(blob,16,relLen);Put(blob,20,no);
  Tag(blob,ro,"REL0");Put(blob,ro+4,relLen-8);Put(blob,ro+8,start-8);Put(blob,ro+12,keyOff);Put(blob,ro+16,valOff);
  Buffer.BlockCopy(key,0,blob,ro+keyOff,key.Length);Buffer.BlockCopy(value,0,blob,ro+valOff,value.Length);
  Tag(blob,no,"NOF0");Put(blob,no+4,16);Put(blob,no+8,2);Put(blob,no+16,12);Put(blob,no+20,16);
  NiflPatcher.ValidateLayout(blob);var patch=NiflPatcher.Rebuild(blob,dict);Check(patch.Item2==1);NiflPatcher.ValidateLayout(patch.Item1);
  int offset=ro+BitConverter.ToInt32(patch.Item1,ro+16);Check(Encoding.Unicode.GetString(patch.Item1,offset,Encoding.Unicode.GetByteCount("Начать"))=="Начать");
  Check(NiflPatcher.Rebuild(patch.Item1,dict).Item2==0);
  Put(blob,no+16,999999);bool rejected=false;try{NiflPatcher.ValidateLayout(blob);}catch(InvalidDataException){rejected=true;}Check(rejected);
  Console.WriteLine("C# smoke: dictionary, path guard, NIFL roundtrip, repeated application, malformed pointer passed.");
  return 0;
 }
}
