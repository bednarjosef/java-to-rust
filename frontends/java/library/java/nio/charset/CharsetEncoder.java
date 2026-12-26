package library.java.nio.charset;

import java.nio.charset.CharacterCodingException;
import java.nio.charset.Charset;
import library.java.nio.ByteBuffer;
import library.java.nio.CharBuffer;

/** Makes characters bytes, in UTF-8, or in a set of characters with one byte for each. */
public class CharsetEncoder {
    private final Charset charset;
    /** The last character that there are bytes for. */
    private final int last;
    private byte[] replacement = {'?'};
    private CodingErrorAction malformed = CodingErrorAction.REPORT;
    private CodingErrorAction unmappable = CodingErrorAction.REPORT;

    public CharsetEncoder(Charset charset) {
        this.charset = charset;
        this.last = switch (charset.name()) {
            case "UTF-8" -> Character.MAX_CODE_POINT;
            case "ISO-8859-1" -> 0xff;
            case "US-ASCII" -> 0x7f;
            default -> throw new UnsupportedOperationException("an encoder for " + charset);
        };
    }

    public final Charset charset() {
        return charset;
    }

    public final byte[] replacement() {
        return replacement;
    }

    public final CharsetEncoder replaceWith(byte[] bytes) {
        replacement = bytes;
        return this;
    }

    public final CharsetEncoder onMalformedInput(CodingErrorAction action) {
        malformed = action;
        return this;
    }

    public final CharsetEncoder onUnmappableCharacter(CodingErrorAction action) {
        unmappable = action;
        return this;
    }

    public final float averageBytesPerChar() {
        return last > 0xff ? 1.1f : 1;
    }

    public final float maxBytesPerChar() {
        return last > 0xff ? 3 : 1;
    }

    public final CharsetEncoder reset() {
        return this;
    }

    public final CoderResult flush(ByteBuffer to) {
        return CoderResult.UNDERFLOW;
    }

    public boolean canEncode(char c) {
        return c <= last && !Character.isSurrogate(c);
    }

    public boolean canEncode(CharSequence text) {
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (Character.isHighSurrogate(c) && i + 1 < text.length() && Character.isLowSurrogate(text.charAt(i + 1)) && last > 0xffff) {
                i++;
            } else if (!canEncode(c)) {
                return false;
            }
        }
        return true;
    }

    public final CoderResult encode(CharBuffer from, ByteBuffer to, boolean isEnd) {
        while (from.hasRemaining()) {
            char first = from.charAt(0);
            boolean isPair = Character.isHighSurrogate(first) && from.length() > 1 && Character.isLowSurrogate(from.charAt(1));
            if (Character.isHighSurrogate(first) && from.length() == 1 && !isEnd) {
                return CoderResult.UNDERFLOW;
            }
            int size = isPair ? 2 : 1;
            int code = isPair ? Character.toCodePoint(first, from.charAt(1)) : first;
            boolean isWrong = !isPair && Character.isSurrogate(first);
            byte[] bytes;
            if (!isWrong && code <= last) {
                bytes = bytes(code);
            } else {
                CodingErrorAction action = isWrong ? malformed : unmappable;
                if (action == CodingErrorAction.REPORT) {
                    return isWrong ? CoderResult.malformedForLength(size) : CoderResult.unmappableForLength(size);
                }
                bytes = action == CodingErrorAction.REPLACE ? replacement : new byte[0];
            }
            if (to.remaining() < bytes.length) {
                return CoderResult.OVERFLOW;
            }
            to.put(bytes);
            from.position(from.position() + size);
        }
        return CoderResult.UNDERFLOW;
    }

    public final ByteBuffer encode(CharBuffer from) throws CharacterCodingException {
        ByteBuffer to = ByteBuffer.allocate((int) (from.remaining() * maxBytesPerChar()));
        CoderResult result = encode(from, to, true);
        if (!result.isUnderflow()) {
            result.throwException();
        }
        return to.flip();
    }

    private byte[] bytes(int code) {
        if (code <= 0x7f || last <= 0xff) {
            return new byte[] {(byte) code};
        }
        if (code <= 0x7ff) {
            return new byte[] {(byte) (0xc0 | code >> 6), (byte) (0x80 | code & 0x3f)};
        }
        if (code <= 0xffff) {
            return new byte[] {(byte) (0xe0 | code >> 12), (byte) (0x80 | code >> 6 & 0x3f), (byte) (0x80 | code & 0x3f)};
        }
        return new byte[] {(byte) (0xf0 | code >> 18), (byte) (0x80 | code >> 12 & 0x3f), (byte) (0x80 | code >> 6 & 0x3f),
            (byte) (0x80 | code & 0x3f)};
    }
}
