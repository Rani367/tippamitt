// C-callable plumbing shared by the speech bridge. Rust owns every `context` pointer until it is
// handed over here, and gets it back exactly once through `release`, after the last callback.

import Foundation

public typealias TextCallback = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<UInt8>, Int) -> Void
public typealias AudioCallback = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<Float>?, Int, Double) -> Void
public typealias ReleaseCallback = @convention(c) (UnsafeMutableRawPointer) -> Void

/// Values match `Kind` in src/recognizer/apple.rs.
enum TextKind: Int32 {
    case committed = 0
    case tentative = 1
    case done = 2
    case failed = 3
}

final class TextSink: @unchecked Sendable {
    private let context: UnsafeMutableRawPointer
    private let emit: TextCallback
    private let release: ReleaseCallback

    init(context: UnsafeMutableRawPointer, emit: @escaping TextCallback, release: @escaping ReleaseCallback) {
        self.context = context
        self.emit = emit
        self.release = release
    }

    func send(_ kind: TextKind, _ text: String = "") {
        var text = text
        text.withUTF8 { bytes in
            if let base = bytes.baseAddress {
                emit(context, kind.rawValue, base, bytes.count)
            } else {
                var empty: UInt8 = 0
                emit(context, kind.rawValue, &empty, 0)
            }
        }
    }

    deinit { release(context) }
}

func string(_ pointer: UnsafePointer<CChar>?) -> String {
    pointer.map { String(cString: $0) } ?? ""
}
