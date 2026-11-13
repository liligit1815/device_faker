fn main() {
    println!("cargo:rerun-if-changed=fixtures/android/os/Build.java");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("jvm-classes");
    std::fs::create_dir_all(&output).unwrap();
    let status = std::process::Command::new("javac")
        .args(["--release", "17", "-d"])
        .arg(&output)
        .arg("fixtures/android/os/Build.java")
        .status()
        .expect("JDK 17+ is required to test the production JNI writer");
    assert!(status.success(), "JNI fixture compilation failed");
    println!("cargo:rustc-env=DF_TEST_JVM_CLASSES={}", output.display());
}
