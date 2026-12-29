import CoreGraphics
import Foundation

/// The screen is locked or dark, so nobody is there to talk to. Needs no permission.
@_cdecl("sky_is_locked")
public func isLocked() -> Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    let locked = session?["CGSSessionScreenIsLocked"] as? Bool ?? false
    return locked || CGDisplayIsAsleep(CGMainDisplayID()) != 0
}

@_cdecl("sky_saves_power")
public func savesPower() -> Bool { ProcessInfo.processInfo.isLowPowerModeEnabled }
