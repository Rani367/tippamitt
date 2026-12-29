// C-callable plumbing shared by the speech bridge. Rust owns every `context` pointer until it is
// handed over here, and gets it back exactly once through `release`, after the last callback.

import Foundation

/// Context, kind, which language of those asked for, how sure, and the text.
public typealias TextCallback = @convention(c) (UnsafeMutableRawPointer, Int32, Int32, Float, UnsafePointer<UInt8>, Int) -> Void
public typealias AudioCallback = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<Float>?, Int, Double) -> Void
public typealias ReleaseCallback = @convention(c) (UnsafeMutableRawPointer) -> Void

/// Values match `Kind` in src/recognizer/apple.rs.
enum TextKind: Int32 {
    case committed = 0
    case tentative = 1
    case done = 2
    case failed = 3
    /// This language listens. Comes before any text in it.
    case present = 4
}

/// For text that comes without a word on how sure it is.
let unmeasured: Float = -1

final class TextSink: @unchecked Sendable {
    private let context: UnsafeMutableRawPointer
    private let emit: TextCallback
    private let release: ReleaseCallback

    init(context: UnsafeMutableRawPointer, emit: @escaping TextCallback, release: @escaping ReleaseCallback) {
        self.context = context
        self.emit = emit
        self.release = release
    }

    func send(_ kind: TextKind, _ text: String = "", language: Int32 = 0, sure: Float = unmeasured) {
        withBytes(text) { emit(context, kind.rawValue, language, sure, $0, $1) }
    }

    deinit { release(context) }
}

/// The text as UTF-8, and never a null pointer.
func withBytes(_ text: String, _ use: (UnsafePointer<UInt8>, Int) -> Void) {
    var text = text
    text.withUTF8 { bytes in
        if let base = bytes.baseAddress {
            use(base, bytes.count)
        } else {
            var empty: UInt8 = 0
            use(&empty, 0)
        }
    }
}

/// One item on each line.
func lines(_ pointer: UnsafePointer<CChar>?) -> [String] {
    string(pointer).split(separator: "\n").map(String.init)
}

func string(_ pointer: UnsafePointer<CChar>?) -> String {
    pointer.map { String(cString: $0) } ?? ""
}
