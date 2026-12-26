import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;

/** Digests of what is given at once and in pieces, by names that the program knows and one that it is told. */
public class DigestsOfTexts {
    static String hex(byte[] bytes) {
        StringBuilder out = new StringBuilder();
        for (byte b : bytes) {
            out.append(Character.forDigit(b >> 4 & 0xf, 16)).append(Character.forDigit(b & 0xf, 16));
        }
        return out.toString();
    }

    static byte[] sha256(byte[] data) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(data);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The digest of blocks that each know the one before. */
    static byte[] chained(String... blocks) throws NoSuchAlgorithmException {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] before = new byte[32];
        for (String block : blocks) {
            digest.update(before);
            digest.update((byte) block.length());
            digest.update(block.getBytes(StandardCharsets.UTF_8));
            before = digest.digest();
        }
        return before;
    }

    static String by(String algorithm, String text) {
        try {
            MessageDigest digest = MessageDigest.getInstance(algorithm);
            byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
            digest.update(bytes, 0, 1);
            digest.update(bytes, 1, bytes.length - 1);
            return digest.getDigestLength() + " " + hex(digest.digest());
        } catch (NoSuchAlgorithmException e) {
            return "none: " + e.getMessage();
        }
    }

    public static void main(String[] args) throws NoSuchAlgorithmException {
        System.out.println(hex(sha256("abc".getBytes(StandardCharsets.UTF_8))));
        System.out.println(hex(sha256(new byte[0])));
        System.out.println(hex(chained("first", "second", "third")));
        for (String name : new String[] {"MD5", "SHA-1", "SHA-256", "SHA-512", "SHA-2"}) {
            System.out.println(name + " " + by(name, "the quick brown fox"));
        }
        byte[] one = sha256(new byte[] {1, 2, 3});
        byte[] other = sha256(new byte[] {1, 2, 3});
        System.out.println(MessageDigest.isEqual(one, other));
        other[31]++;
        System.out.println(MessageDigest.isEqual(one, other));
    }
}
