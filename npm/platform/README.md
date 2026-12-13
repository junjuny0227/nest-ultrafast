# @nest-ultrafast/{platform}

The {platform} binaries of [nest-ultrafast](https://www.npmjs.com/package/nest-ultrafast):
`bin/nest-ultrafast`, the CLI, and `bin/nest-ultrafast-engine`, the prebuilt engine it
copies into every application it builds.

Do not install this package directly. Install `nest-ultrafast`, which lists every platform
package as an optional dependency, so npm installs only the one that matches the machine's
os, cpu and libc:

```sh
npm i -D nest-ultrafast
npx nest-ultrafast build
```

For building on this machine an application for another platform (`--target`), see the
nest-ultrafast documentation: <https://junjuny0227.github.io/nest-ultrafast/>.
