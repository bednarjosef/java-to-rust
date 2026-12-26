import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.zip.Adler32;
import java.util.zip.CRC32;
import java.util.zip.Checksum;

/** Records in a buffer of bytes, each with its checksum. */
public class SumsAndBuffers {
    record Reading(int station, long time, double value, String note) {
        void write(ByteBuffer out) {
            byte[] text = note.getBytes(StandardCharsets.UTF_8);
            int from = out.position();
            out.putInt(station).putLong(time).putDouble(value).putShort((short) text.length).put(text);
            out.putInt((int) sum(new CRC32(), out.array(), from, out.position() - from));
        }

        static Reading read(ByteBuffer in) {
            int from = in.position();
            int station = in.getInt();
            long time = in.getLong();
            double value = in.getDouble();
            byte[] text = new byte[in.getShort()];
            in.get(text);
            int size = in.position() - from;
            int known = in.getInt();
            if (known != (int) sum(new CRC32(), in.array(), from, size)) {
                throw new IllegalStateException("the record at " + from + " is broken");
            }
            return new Reading(station, time, value, new String(text, StandardCharsets.UTF_8));
        }
    }

    static long sum(Checksum by, byte[] bytes, int from, int count) {
        by.update(bytes, from, count);
        return by.getValue();
    }

    static String hex(byte[] bytes, int count) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < count; i++) {
            out.append(Character.forDigit(bytes[i] >> 4 & 15, 16)).append(Character.forDigit(bytes[i] & 15, 16));
        }
        return out.toString();
    }

    public static void main(String[] args) {
        ByteBuffer buffer = ByteBuffer.allocate(256);
        new Reading(7, 1_700_000_000_000L, 21.5, "mild").write(buffer);
        new Reading(12, 1_700_000_060_000L, -3.25, "frost").write(buffer);
        System.out.println(buffer.position() + " " + hex(buffer.array(), buffer.position()));
        buffer.flip();
        while (buffer.hasRemaining()) {
            System.out.println(Reading.read(buffer));
        }
        buffer.rewind();
        buffer.put(5, (byte) 99);
        try {
            Reading.read(buffer);
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }

        ByteBuffer little = ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putInt(0x01020304).putInt(-2);
        System.out.println(hex(little.array(), 8) + " " + little.getInt(4) + " " + little.order() + " " + little.remaining());
        byte[] text = "123456789".getBytes(StandardCharsets.UTF_8);
        System.out.println(Long.toHexString(sum(new CRC32(), text, 0, 9)) + " " + Long.toHexString(sum(new Adler32(), text, 0, 9)));
        CRC32 crc = new CRC32();
        for (byte b : text) {
            crc.update(b);
        }
        System.out.println(Long.toHexString(crc.getValue()));
    }
}
