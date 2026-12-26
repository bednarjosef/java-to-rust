import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

/** Records written as bytes, and read back from them. */
public class RecordsInBytes {
    record Reading(String place, long at, double value, boolean checked) {
        void write(DataOutputStream out) throws IOException {
            out.writeUTF(place);
            out.writeLong(at);
            out.writeDouble(value);
            out.writeBoolean(checked);
        }

        static Reading read(DataInputStream in) throws IOException {
            return new Reading(in.readUTF(), in.readLong(), in.readDouble(), in.readBoolean());
        }
    }

    static byte[] packed(List<Reading> all) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(bytes)) {
            out.writeInt(0xCAFEBABE);
            out.writeShort(all.size());
            for (Reading r : all) {
                r.write(out);
            }
            out.writeByte(all.size() % 7);
        }
        return bytes.toByteArray();
    }

    static List<Reading> unpacked(byte[] bytes) throws IOException {
        DataInputStream in = new DataInputStream(new ByteArrayInputStream(bytes));
        if (in.readInt() != 0xCAFEBABE) {
            throw new IOException("not readings");
        }
        int count = in.readUnsignedShort();
        List<Reading> all = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            all.add(Reading.read(in));
        }
        System.out.println("rest " + in.readByte());
        return all;
    }

    public static void main(String[] args) throws IOException {
        byte[] bytes = packed(List.of(new Reading("roof", 1234567890123L, -3.5, true), new Reading("caf\u00e9", -1, 0.1, false)));
        System.out.println(bytes.length + " " + (bytes[0] & 0xff) + " " + bytes[bytes.length - 1]);
        for (Reading r : unpacked(bytes)) {
            System.out.println(r);
        }
        bytes[0] = 0;
        try {
            unpacked(bytes);
        } catch (IOException e) {
            System.out.println(e.getMessage());
        }
        try {
            unpacked(new byte[] {(byte) 0xCA, (byte) 0xFE});
        } catch (EOFException e) {
            System.out.println("too short");
        }
    }
}
