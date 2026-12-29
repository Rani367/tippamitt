import CoreAudio
import Foundation
func ids(_ o: AudioObjectID,_ s: AudioObjectPropertySelector)->[AudioObjectID]{var a=AudioObjectPropertyAddress(mSelector:s,mScope:kAudioObjectPropertyScopeGlobal,mElement:0);var n:UInt32=0;AudioObjectGetPropertyDataSize(o,&a,0,nil,&n);var v=[AudioObjectID](repeating:0,count:Int(n)/4);AudioObjectGetPropertyData(o,&a,0,nil,&n,&v);return v}
func u32(_ o: AudioObjectID,_ s: AudioObjectPropertySelector)->UInt32{var a=AudioObjectPropertyAddress(mSelector:s,mScope:kAudioObjectPropertyScopeGlobal,mElement:0);var n:UInt32=4;var v:UInt32=0;AudioObjectGetPropertyData(o,&a,0,nil,&n,&v);return v}
func str(_ o: AudioObjectID,_ s: AudioObjectPropertySelector)->String{var a=AudioObjectPropertyAddress(mSelector:s,mScope:kAudioObjectPropertyScopeGlobal,mElement:0);var n=UInt32(MemoryLayout<CFString?>.size);var v:Unmanaged<CFString>?;AudioObjectGetPropertyData(o,&a,0,nil,&n,&v);return v?.takeRetainedValue() as String? ?? ""}
let t=Date();let p=ids(AudioObjectID(kAudioObjectSystemObject),kAudioHardwarePropertyProcessObjectList)
let using=p.filter{u32($0,kAudioProcessPropertyIsRunningInput) != 0}.count
for q in p where u32(q,kAudioProcessPropertyIsRunningInput) != 0 { let b=str(q,kAudioProcessPropertyBundleID); print("input:", b.hasPrefix("com.apple.") ? b : (b.isEmpty ? "(no bundle id)" : "(an app)")) }
let t2=Date(); for _ in 0..<20 { _ = ids(AudioObjectID(kAudioObjectSystemObject),kAudioHardwarePropertyProcessObjectList).filter{u32($0,kAudioProcessPropertyIsRunningInput) != 0}.count }
print("one look", Int(Date().timeIntervalSince(t2)*1e6/20), "us")
print("processes",p.count,"using input",using,"in",Int(Date().timeIntervalSince(t)*1e6),"us")
for d in ids(AudioObjectID(kAudioObjectSystemObject),kAudioHardwarePropertyDevices){let k=u32(d,kAudioDevicePropertyTransportType);print(String(bytes:[UInt8(k>>24),UInt8(k>>16&255),UInt8(k>>8&255),UInt8(k&255)],encoding:.ascii) ?? "?")}
