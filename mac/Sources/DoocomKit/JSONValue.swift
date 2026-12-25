import Foundation

/// 엔진과 주고받는 값. 명령의 인자와 물음의 답이 모두 이것이다.
public enum JSONValue: Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])

    public var bool: Bool? { if case .bool(let value) = self { value } else { nil } }
    public var number: Double? { if case .number(let value) = self { value } else { nil } }
    public var string: String? { if case .string(let value) = self { value } else { nil } }
    public var array: [JSONValue]? { if case .array(let value) = self { value } else { nil } }
    public var object: [String: JSONValue]? { if case .object(let value) = self { value } else { nil } }

    public subscript(key: String) -> JSONValue? { object?[key] }

    init(parsing text: String) {
        self = (try? JSONDecoder().decode(JSONValue.self, from: Data(text.utf8))) ?? .null
    }

    var text: String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return (try? encoder.encode(self)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
    }

    /// 답을 화면이 쓰는 타입으로. 꼴이 다르면 `nil`이다.
    func decoded<T: Decodable>(_ type: T.Type) -> T? {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(type, from: Data(text.utf8))
    }
}

extension JSONValue: Codable {
    public init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        if value.decodeNil() { self = .null }
        // 참·거짓을 먼저 본다. 숫자로 읽히는 참은 없다.
        else if let own = try? value.decode(Bool.self) { self = .bool(own) }
        else if let own = try? value.decode(Double.self) { self = .number(own) }
        else if let own = try? value.decode(String.self) { self = .string(own) }
        else if let own = try? value.decode([JSONValue].self) { self = .array(own) }
        else { self = .object(try value.decode([String: JSONValue].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case .null: try value.encodeNil()
        case .bool(let own): try value.encode(own)
        // 엔진의 정수 인자는 1.0을 받지 않는다.
        case .number(let own): if let whole = Int(exactly: own) { try value.encode(whole) } else { try value.encode(own) }
        case .string(let own): try value.encode(own)
        case .array(let own): try value.encode(own)
        case .object(let own): try value.encode(own)
        }
    }
}

extension JSONValue: ExpressibleByStringLiteral, ExpressibleByFloatLiteral, ExpressibleByIntegerLiteral, ExpressibleByBooleanLiteral,
    ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral
{
    public init(stringLiteral value: String) { self = .string(value) }
    public init(floatLiteral value: Double) { self = .number(value) }
    public init(integerLiteral value: Int) { self = .number(Double(value)) }
    public init(booleanLiteral value: Bool) { self = .bool(value) }
    public init(arrayLiteral elements: JSONValue...) { self = .array(elements) }
    public init(dictionaryLiteral elements: (String, JSONValue)...) { self = .object(Dictionary(elements) { $1 }) }
}

// MARK: 안쪽의 값

extension JSONValue {
    /// `set.underline.kind`처럼 점으로 이은 길로 안쪽의 값을 본다.
    public subscript(path path: String) -> JSONValue? {
        path.split(separator: ".").reduce(Optional(self)) { $0?[String($1)] }
    }

    /// 길의 값을 바꾼다. 가는 길에 없거나 묶음이 아닌 것(`"none"`)은 새 묶음이 된다.
    public mutating func set(_ path: String, _ value: JSONValue) {
        let parts = path.split(separator: ".", maxSplits: 1).map(String.init)
        var own = object ?? [:]
        if parts.count == 1 { own[parts[0]] = value } else {
            var inner = own[parts[0]] ?? [:]
            inner.set(parts[1], value)
            own[parts[0]] = inner
        }
        self = .object(own)
    }
}

/// 엔진이 답한 지금 값과, 고른 곳에서 서로 달라 답에서 빠진 것의 이름
public struct Properties: Equatable, Sendable, Decodable {
    /// 그 명령에 그대로 줄 수 있는 인자
    public var params: JSONValue
    /// `size`, `font.hangul`처럼 `set` 안에서의 이름
    public var mixed: Set<String>
    /// 인자와 꼴이 다른 지금 값(`cell.border`의 변마다의 선)
    public var details: JSONValue?

    public init(_ params: JSONValue = [:], mixed: Set<String> = [], details: JSONValue? = nil) { (self.params, self.mixed, self.details) = (params, mixed, details) }

    public subscript(path: String) -> JSONValue? { params[path: path] }

    /// 이 값이나 이 값을 품거나 이 값에 든 것이 섞였는가
    public func isMixed(_ path: String) -> Bool {
        let name = path.hasPrefix("set.") ? String(path.dropFirst(4)) : path
        return mixed.contains { $0 == name || $0.hasPrefix(name + ".") || name.hasPrefix($0 + ".") }
    }
}

/// 엔진에 시킬 일 하나
public struct EngineOperation: Equatable, Sendable {
    public let command: String
    public var params: [String: JSONValue]

    public init(_ command: String, _ params: [String: JSONValue]) { (self.command, self.params) = (command, params) }

    var json: JSONValue { ["do": .string(command), "with": .object(params)] }
}
