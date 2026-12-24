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

/// 고른 곳의 속성들. 열쇠는 그것을 바꾸는 명령의 인자 이름과 같다. 없는 열쇠는 엔진이 모르는 것이고, `null`은 고른 곳 안에서 값이 섞인 것이다.
public struct Properties: Equatable, Sendable {
    public var values: [String: JSONValue]

    public init(_ values: [String: JSONValue] = [:]) { self.values = values }

    public func knows(_ key: String) -> Bool { values[key] != nil }
    public func isMixed(_ key: String) -> Bool { values[key] == .null }
    public func bool(_ key: String) -> Bool? { values[key]?.bool }
    public func number(_ key: String) -> Double? { values[key]?.number }
    /// 언어마다 다를 수 있는 값이면 한글의 것
    public func string(_ key: String) -> String? { values[key]?.string ?? values[key]?["hangul"]?.string }
    public func perLanguage(_ key: String, _ language: String) -> JSONValue? { values[key]?.object.map { $0[language] ?? .null } ?? values[key] }
}
