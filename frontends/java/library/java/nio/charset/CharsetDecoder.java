package library.java.nio.charset;

import java.nio.charset.CharacterCodingException;
import java.nio.charset.Charset;
import library.java.nio.ByteBuffer;
import library.java.nio.CharBuffer;

/** Makes bytes characters, in UTF-8, or in a set of characters with one byte for each. */
public class CharsetDecoder {
    private final Charset charset;
    /** The last character that is one byte. */
    private final int last;
    private String replacement = "\uFFFD";
    private CodingErrorAction malformed = CodingErrorAction.REPORT;
    private CodingErrorAction unmappable = CodingErrorAction.REPORT;

    public CharsetDecoder(Charset charset) {
        this.charset = charset;
        this.last = charset.name().equals("ISO-8859-1") ? 0xff : 0x7f;
    }

    public final Charset charset() {
        return charset;
    }

    public final String replacement() {
        return replacement;
    }

    public final CharsetDecoder replaceWith(String text) {
        replacement = text;
        return this;
    }

    public CodingErrorAction malformedInputAction() {
        return malformed;
    }

    public CodingErrorAction unmappableCharacterAction() {
        return unmappable;
    }

    public final CharsetDecoder onMalformedInput(CodingErrorAction action) {
        malformed = action;
        return this;
    }

    public final CharsetDecoder onUnmappableCharacter(CodingErrorAction action) {
        unmappable = action;
        return this;
    }

    public final float averageCharsPerByte() {
        return 1;
    }

    public final float maxCharsPerByte() {
        return 1;
    }

    public final CharsetDecoder reset() {
        return this;
    }

    public final CoderResult flush(CharBuffer to) {
        return CoderResult.UNDERFLOW;
    }

    public final CoderResult decode(ByteBuffer from, CharBuffer to, boolean isEnd) {
        while (from.hasRemaining()) {
            int first = from.get(from.position()) & 0xff;
            int size = first <= last ? 1 : size(first);
            int fine = size == 0 ? 0 : right(from, first, size);
            if (fine == size && size > 0) {
                int code = first <= last ? first : code(from, first, size);
                if (to.remaining() < Character.charCount(code)) {
                    return CoderResult.OVERFLOW;
                }
                to.put(Character.toChars(code));
                from.position(from.position() + size);
                continue;
            }
            if (fine == from.remaining() && !isEnd) {
                return CoderResult.UNDERFLOW;
            }
            int wrong = Math.max(fine, 1);
            if (malformed == CodingErrorAction.REPORT) {
                return CoderResult.malformedForLength(wrong);
            }
            if (malformed == CodingErrorAction.REPLACE) {
                if (to.remaining() < replacement.length()) {
                    return CoderResult.OVERFLOW;
                }
                to.put(replacement);
            }
            from.position(from.position() + wrong);
        }
        return CoderResult.UNDERFLOW;
    }

    public final CharBuffer decode(ByteBuffer from) throws CharacterCodingException {
        CharBuffer to = CharBuffer.allocate(from.remaining() + replacement.length());
        while (true) {
            CoderResult result = decode(from, to, true);
            if (result.isUnderflow()) {
                return to.flip();
            }
            if (!result.isOverflow()) {
                result.throwException();
            }
            to = CharBuffer.allocate(2 * to.capacity()).put(to.flip());
        }
    }

    /** How many bytes the character has that begins with this one, or 0 if none does. */
    private int size(int first) {
        if (last == 0x7f && !charset.name().equals("UTF-8")) {
            return 0;
        }
        return first < 0xc2 ? 0 : first < 0xe0 ? 2 : first < 0xf0 ? 3 : first < 0xf5 ? 4 : 0;
    }

    /** How many of its bytes are there and right. */
    private static int right(ByteBuffer from, int first, int size) {
        for (int i = 1; i < size; i++) {
            if (i >= from.remaining()) {
                return i;
            }
            int next = from.get(from.position() + i) & 0xff;
            int least = i > 1 ? 0x80 : first == 0xe0 ? 0xa0 : first == 0xf0 ? 0x90 : 0x80;
            int most = i > 1 ? 0xbf : first == 0xed ? 0x9f : first == 0xf4 ? 0x8f : 0xbf;
            if (next < least || next > most) {
                return i;
            }
        }
        return size;
    }

    private static int code(ByteBuffer from, int first, int size) {
        int code = first & 0xff >> size + 1;
        for (int i = 1; i < size; i++) {
            code = code << 6 | from.get(from.position() + i) & 0x3f;
        }
        return code;
    }
}
