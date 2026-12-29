import AVFoundation
import Speech

/// Values match `Access` in src/permission.rs. Reading a status never shows a prompt.
private func code(_ status: AVAuthorizationStatus) -> Int32 {
    switch status {
    case .notDetermined: 0
    case .authorized: 1
    default: 2
    }
}

private func code(_ status: SFSpeechRecognizerAuthorizationStatus) -> Int32 {
    switch status {
    case .notDetermined: 0
    case .authorized: 1
    default: 2
    }
}

@_cdecl("sky_microphone_access")
public func microphoneAccess() -> Int32 {
    code(AVCaptureDevice.authorizationStatus(for: .audio))
}

@_cdecl("sky_speech_access")
public func speechAccess() -> Int32 {
    code(SFSpeechRecognizer.authorizationStatus())
}

/// Shows the system prompt if the person has not decided yet, and waits for the answer.
@_cdecl("sky_request_microphone")
public func requestMicrophone() -> Int32 {
    let answered = DispatchSemaphore(value: 0)
    AVCaptureDevice.requestAccess(for: .audio) { _ in answered.signal() }
    answered.wait()
    return microphoneAccess()
}

@_cdecl("sky_request_speech")
public func requestSpeech() -> Int32 {
    let answered = DispatchSemaphore(value: 0)
    SFSpeechRecognizer.requestAuthorization { _ in answered.signal() }
    answered.wait()
    return speechAccess()
}
