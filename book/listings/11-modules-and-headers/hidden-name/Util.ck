mod Util

record Secret { code: Int }

fn open(s: Secret) -> Int = s.code
