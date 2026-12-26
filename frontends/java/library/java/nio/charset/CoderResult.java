package library.java.nio.charset;

import java.nio.BufferOverflowException;
import java.nio.BufferUnderflowException;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.MalformedInputException;
import java.nio.charset.UnmappableCharacterException;

/** How far bytes were made characters, or characters bytes: until there were no more, no room, or a wrong one. */
public final class CoderResult {
    private enum Kind {
        UNDERFLOW, OVERFLOW, MALFORMED, UNMAPPABLE
    }

    public static final CoderResult UNDERFLOW = new CoderResult(Kind.UNDERFLOW, 0);
    public static final CoderResult OVERFLOW = new CoderResult(Kind.OVERFLOW, 0);

    private final Kind kind;
    private final int length;

    private CoderResult(Kind kind, int length) {
        this.kind = kind;
        this.length = length;
    }

    public static CoderResult malformedForLength(int length) {
        return new CoderResult(Kind.MALFORMED, length);
    }

    public static CoderResult unmappableForLength(int length) {
        return new CoderResult(Kind.UNMAPPABLE, length);
    }

    public boolean isUnderflow() {
        return kind == Kind.UNDERFLOW;
    }

    public boolean isOverflow() {
        return kind == Kind.OVERFLOW;
    }

    public boolean isMalformed() {
        return kind == Kind.MALFORMED;
    }

    public boolean isUnmappable() {
        return kind == Kind.UNMAPPABLE;
    }

    public boolean isError() {
        return isMalformed() || isUnmappable();
    }

    public int length() {
        if (!isError()) {
            throw new UnsupportedOperationException();
        }
        return length;
    }

    public void throwException() throws CharacterCodingException {
        switch (kind) {
            case UNDERFLOW -> throw new BufferUnderflowException();
            case OVERFLOW -> throw new BufferOverflowException();
            case MALFORMED -> throw new MalformedInputException(length);
            case UNMAPPABLE -> throw new UnmappableCharacterException(length);
        }
    }

    @Override
    public String toString() {
        return isError() ? kind + "[" + length + "]" : kind.toString();
    }
}
