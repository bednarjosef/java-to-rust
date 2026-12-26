package library.java.security;

import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.List;

/** Keeps the bytes that it is given until it is asked for their digest. */
public class MessageDigest {
    private final java.security.MessageDigest algorithm;
    private final List<Byte> bytes = new ArrayList<>();

    private MessageDigest(java.security.MessageDigest algorithm) {
        this.algorithm = algorithm;
    }

    public static MessageDigest getInstance(String name) throws NoSuchAlgorithmException {
        java.security.MessageDigest algorithm = java.security.MessageDigest.getInstance(name);
        if (algorithm.getDigestLength() == 0) {
            throw new NoSuchAlgorithmException(name + " MessageDigest not available");
        }
        return new MessageDigest(algorithm);
    }

    public static boolean isEqual(byte[] one, byte[] other) {
        return java.util.Arrays.equals(one, other);
    }

    public String getAlgorithm() {
        return algorithm.getAlgorithm();
    }

    public int getDigestLength() {
        return algorithm.getDigestLength();
    }

    public void update(byte one) {
        bytes.add(one);
    }

    public void update(byte[] all) {
        for (byte b : all) {
            bytes.add(b);
        }
    }

    public void update(byte[] from, int start, int count) {
        for (int i = start; i < start + count; i++) {
            bytes.add(from[i]);
        }
    }

    public byte[] digest() {
        byte[] all = new byte[bytes.size()];
        for (int i = 0; i < all.length; i++) {
            all[i] = bytes.get(i);
        }
        bytes.clear();
        return algorithm.digest(all);
    }

    public byte[] digest(byte[] last) {
        update(last);
        return digest();
    }

    public void reset() {
        bytes.clear();
    }

    @Override
    public MessageDigest clone() {
        MessageDigest copy = new MessageDigest(algorithm);
        copy.bytes.addAll(bytes);
        return copy;
    }
}
