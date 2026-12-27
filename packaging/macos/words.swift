// Prints the words in a picture, one line for each place: swift packaging/macos/words.swift <picture>
// What a test asks of a window that was really drawn: an app without fonts opens just as well.
import Foundation
import Vision

let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.recognitionLanguages = ["en-US"]
try VNImageRequestHandler(url: URL(fileURLWithPath: CommandLine.arguments[1])).perform([request])
for place in request.results ?? [] {
    if let best = place.topCandidates(1).first { print(best.string) }
}
