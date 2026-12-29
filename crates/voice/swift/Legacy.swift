import AVFoundation
import Speech

/// Before macOS 26: SFSpeechRecognizer, only when it can run on this Mac. It hears one language, the first that is ready.
final class LegacyUtterance: Utterance {
    private let request = SFSpeechAudioBufferRecognitionRequest()
    private let recognizer: SFSpeechRecognizer
    private let format: AVAudioFormat
    private var task: SFSpeechRecognitionTask?

    init?(locales: [Locale], vocabulary: [String], sink: TextSink) {
        guard let index = locales.firstIndex(where: { Self.readiness($0) == .ready }),
            let recognizer = SFSpeechRecognizer(locale: locales[index]),
            let format = AVAudioFormat(standardFormatWithSampleRate: speechRate, channels: 1)
        else { return nil }
        self.recognizer = recognizer
        self.format = format
        // Without a queue of its own it would report on the main queue, which may be blocked.
        recognizer.queue = OperationQueue()
        recognizer.queue.maxConcurrentOperationCount = 1
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
        request.contextualStrings = vocabulary
        let language = Int32(index)
        sink.send(.present, language: language)
        task = recognizer.recognitionTask(with: request) { result, error in
            if let result {
                let text = result.bestTranscription.formattedString
                sink.send(result.isFinal ? .committed : .tentative, text, language: language)
                if result.isFinal { sink.send(.done) }
            } else if let error {
                sink.send(.failed, error.localizedDescription)
            }
        }
    }

    func feed(_ samples: UnsafeBufferPointer<Float>) {
        if let buffer = pcmBuffer(samples, format) { request.append(buffer) }
    }

    func finish() { request.endAudio() }

    func cancel() { task?.cancel() }

    static func readiness(_ locale: Locale) -> Readiness {
        guard let recognizer = SFSpeechRecognizer(locale: locale) else { return .unsupported }
        guard recognizer.supportsOnDeviceRecognition else { return .missingLanguage }
        return SFSpeechRecognizer.authorizationStatus() == .authorized ? .ready : .needsPermission
    }
}
