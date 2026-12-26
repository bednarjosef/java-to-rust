import java.nio.BufferOverflowException;
import java.nio.BufferUnderflowException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.CharBuffer;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CharsetEncoder;
import java.nio.charset.CoderResult;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;

/** Numbers and texts that are written to bytes, and read from them again. */
public class BuffersOfBytes {
    record Point(int x, long y, double z) {
        void write(ByteBuffer to) {
            to.putInt(x).putLong(y).putDouble(z);
        }

        static Point read(ByteBuffer from) {
            return new Point(from.getInt(), from.getLong(), from.getDouble());
        }
    }

    static String hex(byte[] bytes) {
        StringBuilder out = new StringBuilder();
        for (byte b : bytes) {
            out.append(String.format("%02x", b));
        }
        return out.toString();
    }

    static String decoded(byte[] bytes, int room, CodingErrorAction action) {
        CharsetDecoder decoder = StandardCharsets.UTF_8.newDecoder().onMalformedInput(action).onUnmappableCharacter(action);
        ByteBuffer from = ByteBuffer.wrap(bytes);
        CharBuffer to = CharBuffer.allocate(room);
        StringBuilder log = new StringBuilder();
        while (true) {
            CoderResult result = decoder.decode(from, to, true);
            to.flip();
            if (result.isUnderflow()) {
                return log + to.toString();
            }
            if (result.isOverflow()) {
                log.append(to).append('|');
                to.clear();
            } else {
                log.append(to).append('<').append(result).append(result.length()).append('>');
                from.position(from.position() + result.length());
                to.clear();
            }
        }
    }

    public static void main(String[] args) {
        ByteBuffer buffer = ByteBuffer.allocate(48);
        new Point(-7, 1L << 40, 0.5).write(buffer);
        System.out.println(buffer.position() + " " + buffer.remaining() + " " + buffer);
        buffer.flip();
        System.out.println(Point.read(buffer) + " " + buffer.hasRemaining());
        buffer.clear();
        buffer.order(ByteOrder.LITTLE_ENDIAN).putShort((short) 258).putInt(1).put((byte) 9).putFloat(1.5f);
        System.out.println(hex(java.util.Arrays.copyOf(buffer.array(), buffer.position())) + " " + buffer.order());
        buffer.flip();
        System.out.println(buffer.getShort() + " " + buffer.getInt(2) + " " + buffer.get(6) + " " + buffer.getFloat(7) + " " + buffer.position());
        try {
            ByteBuffer.allocate(3).putInt(1);
        } catch (BufferOverflowException e) {
            System.out.println("no room");
        }
        try {
            ByteBuffer.wrap(new byte[] {1, 2, 3}, 1, 2).getInt();
        } catch (BufferUnderflowException e) {
            System.out.println("too few");
        }

        byte[] text = "h\u00e9llo \u20ac \ud83d\ude00!".getBytes(StandardCharsets.UTF_8);
        System.out.println(text.length + " " + decoded(text, 4, CodingErrorAction.REPORT));
        byte[] wrong = {'a', (byte) 0xe2, (byte) 0x82, 'b', (byte) 0xff, (byte) 0xc3};
        System.out.println(decoded(wrong, 20, CodingErrorAction.REPORT));
        System.out.println(decoded(wrong, 20, CodingErrorAction.REPLACE).length() + " " + decoded(wrong, 20, CodingErrorAction.IGNORE));

        CharsetEncoder ascii = StandardCharsets.US_ASCII.newEncoder();
        CharsetEncoder latin = StandardCharsets.ISO_8859_1.newEncoder();
        System.out.println(ascii.canEncode('a') + " " + ascii.canEncode('\u00e9') + " " + latin.canEncode('\u00e9') + " " + latin.canEncode("\u20ac"));

        CharBuffer chars = CharBuffer.wrap("abcdef".toCharArray(), 1, 4);
        CharSequence part = chars.subSequence(1, 3);
        System.out.println(chars + " " + part + " " + chars.length() + " " + chars.charAt(0) + " " + chars.get() + " " + chars);
    }
}
